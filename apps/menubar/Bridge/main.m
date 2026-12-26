// earbeat-bridge: owns one Bluetooth control channel to the AirPods and passes raw packets on.
// The engine (src/link/bridge.rs) writes one command per line and reads one event per line. It starts a
// new helper for every attempt, because only the first channel a process opens is reliable. The helper
// closes the channel and quits when its input ends. Everything runs on the main queue.
#import <CoreBluetooth/CoreBluetooth.h>
#import <Foundation/Foundation.h>
#import <IOBluetooth/IOBluetooth.h>
#import <sys/socket.h>

// Private Bluetooth calls. The public IOBluetooth L2CAP API can't open this channel.
@interface NSObject (EarbeatPrivate)
- (id)classicPeer;
- (int)socketFD;
- (void)setConnectL2CAPCallback:(id)callback;
- (void)setDisconnectL2CAPCallback:(id)callback;
- (void)openL2CAPChannel:(uint16_t)psm;
- (void)closeL2CAPChannel:(uint16_t)psm;
@end

static const uint16_t controlPSM = 0x1001;
static id peer, channel;
static int channelFD = -1;
static dispatch_source_t channelSource, inputSource;

static void emit(NSString *line) {
    puts(line.UTF8String);
    fflush(stdout);
}

static void closed(NSString *reason) {
    if (channelFD < 0) return;
    channelFD = -1;
    if (channelSource) dispatch_source_cancel(channelSource);
    channelSource = nil;
    emit([@"closed " stringByAppendingString:reason]);
}

// The connected AirPods, or else the last paired ones.
static IOBluetoothDevice *findDevice(void) {
    IOBluetoothDevice *found = nil;
    for (IOBluetoothDevice *device in [IOBluetoothDevice pairedDevices]) {
        if (![device.name containsString:@"AirPods"]) continue;
        if (device.isConnected) return device;
        found = device;
    }
    return found;
}

static void reportDevice(void) {
    CBManagerAuthorization allowed = CBCentralManager.authorization;
    if (allowed == CBManagerAuthorizationDenied || allowed == CBManagerAuthorizationRestricted) {
        emit(@"denied");
        return;
    }
    IOBluetoothDevice *device = findDevice();
    emit([NSString stringWithFormat:@"device paired=%d connected=%d", device != nil, device.isConnected]);
}

// Reports AirPods coming and going, so that nothing has to ask again and again.
@interface Watcher : NSObject
@end

@implementation Watcher
- (void)watch:(IOBluetoothDevice *)device {
    if (device.isConnected) [device registerForDisconnectNotification:self selector:@selector(changed:device:)];
}
- (void)changed:(IOBluetoothUserNotification *)notification device:(IOBluetoothDevice *)device {
    if (![device.name containsString:@"AirPods"]) return;
    [self watch:device];
    reportDevice();
}
@end

static Watcher *watcher;

static void readChannel(int fd) {
    uint8_t bytes[8192];
    ssize_t size = recv(fd, bytes, sizeof bytes, MSG_DONTWAIT);
    if (size < 0 && (errno == EAGAIN || errno == EINTR)) return;
    if (size <= 0) {
        closed(@"the AirPods closed the channel");
        return;
    }
    NSMutableString *line = [NSMutableString stringWithString:@"rx "];
    for (ssize_t at = 0; at < size; at++) [line appendFormat:@"%02x", bytes[at]];
    emit(line);
}

static void openChannel(void) {
    IOBluetoothDevice *device = findDevice();
    peer = [device respondsToSelector:@selector(classicPeer)] ? [(id)device classicPeer] : nil;
    if (!peer) {
        emit(@"closed this version of macOS does not offer the channel");
        return;
    }
    [peer setConnectL2CAPCallback:^(id opened, id error) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (![opened respondsToSelector:@selector(socketFD)]) {
                emit([NSString stringWithFormat:@"closed %@", error]);
                return;
            }
            channel = opened;
            int fd = channelFD = [channel socketFD];
            channelSource = dispatch_source_create(DISPATCH_SOURCE_TYPE_READ, fd, 0, dispatch_get_main_queue());
            dispatch_source_set_event_handler(channelSource, ^{ readChannel(fd); });
            dispatch_resume(channelSource);
            emit(@"opened");
        });
    }];
    [peer setDisconnectL2CAPCallback:^(id ended, id error) {
        dispatch_async(dispatch_get_main_queue(), ^{ closed(error ? [error description] : @"disconnected"); });
    }];
    [peer openL2CAPChannel:controlPSM];
}

static void sendPacket(NSString *hex) {
    NSMutableData *packet = [NSMutableData new];
    for (NSUInteger at = 0; at + 1 < hex.length; at += 2) {
        uint8_t byte = strtoul([hex substringWithRange:NSMakeRange(at, 2)].UTF8String, NULL, 16);
        [packet appendBytes:&byte length:1];
    }
    if (channelFD >= 0) send(channelFD, packet.bytes, packet.length, 0);
}

static void run(NSString *line) {
    if ([line isEqual:@"status"]) {
        if (!watcher) {
            watcher = [Watcher new];
            [IOBluetoothDevice registerForConnectNotifications:watcher selector:@selector(changed:device:)];
            [watcher watch:findDevice()];
        }
        reportDevice();
    } else if ([line isEqual:@"connect"]) {
        [findDevice() openConnection];
        reportDevice();
    } else if ([line isEqual:@"open"]) {
        openChannel();
    } else if ([line hasPrefix:@"tx "]) {
        sendPacket([line substringFromIndex:3]);
    } else if ([line isEqual:@"close"]) {
        [peer closeL2CAPChannel:controlPSM];
    }
}

static void readInput(NSMutableData *pending) {
    char bytes[8192];
    ssize_t size = read(STDIN_FILENO, bytes, sizeof bytes);
    if (size <= 0) {
        dispatch_source_cancel(inputSource);
        if (channelFD < 0) exit(0);
        [peer closeL2CAPChannel:controlPSM];
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{ exit(0); });
        return;
    }
    [pending appendBytes:bytes length:size];
    const char *end;
    while ((end = memchr(pending.bytes, '\n', pending.length))) {
        NSUInteger length = end - (const char *)pending.bytes;
        NSString *line = [[NSString alloc] initWithBytes:pending.bytes length:length encoding:NSUTF8StringEncoding];
        [pending replaceBytesInRange:NSMakeRange(0, length + 1) withBytes:NULL length:0];
        run(line);
    }
}

int main(void) {
    @autoreleasepool {
        signal(SIGPIPE, SIG_IGN);
        NSMutableData *pending = [NSMutableData new];
        inputSource = dispatch_source_create(DISPATCH_SOURCE_TYPE_READ, STDIN_FILENO, 0, dispatch_get_main_queue());
        dispatch_source_set_event_handler(inputSource, ^{ readInput(pending); });
        dispatch_resume(inputSource);
        CFRunLoopRun();
    }
}
