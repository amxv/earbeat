// Thin, unchanging Bluetooth bridge: one local client drives it over a private unix socket.
#import <Cocoa/Cocoa.h>
#import <IOBluetooth/IOBluetooth.h>
#import <sys/socket.h>
#import <sys/un.h>
#import <sys/stat.h>
@interface NSObject (P)
- (id)classicPeer; - (int)socketFD; - (uint16_t)outgoingMTU;
- (void)setConnectL2CAPCallback:(id)b; - (void)setDisconnectL2CAPCallback:(id)b;
- (void)openL2CAPChannel:(uint16_t)psm; - (void)closeL2CAPChannel:(uint16_t)psm;
@end
#define SOCK "/tmp/airpods-hr/bridge.sock"
static int cl=-1, fd=-1; static id chan, peer; static IOBluetoothDevice *dev; static dispatch_source_t src, csrc; static NSMutableData *inb;
static void ev(NSString *f, ...) { va_list a; va_start(a,f); NSString *s=[[NSString alloc] initWithFormat:f arguments:a]; va_end(a); s=[s stringByAppendingString:@"\n"]; if(cl>=0) send(cl,s.UTF8String,strlen(s.UTF8String),0); }
static NSString *hx(const uint8_t*b, ssize_t n){ NSMutableString *s=[NSMutableString new]; for(ssize_t i=0;i<n;i++)[s appendFormat:@"%02x",b[i]]; return s; }
static void find(void){ dev=nil; for(IOBluetoothDevice*d in [IOBluetoothDevice pairedDevices]) if([d.name containsString:@"AirPods"]) dev=d; }
static void cmd(NSString *l){
  NSArray *p=[l componentsSeparatedByString:@" "]; NSString *c=p[0];
  if([c isEqual:@"status"]){ find(); ev(@"status found=%d connected=%d channel=%d",dev!=nil,dev.isConnected,fd>=0); }
  else if([c isEqual:@"connect"]){ find(); ev(@"connect 0x%08x connected=%d",dev?[dev openConnection]:-1,dev.isConnected); }
  else if([c isEqual:@"disconnect"]){ find(); ev(@"disconnect 0x%08x",dev?[dev closeConnection]:-1); }
  else if([c isEqual:@"open"]){ find(); peer=[(id)dev classicPeer]; if(!peer){ ev(@"error no-peer"); return; }
    [peer setConnectL2CAPCallback:^(id a,id b){ dispatch_async(dispatch_get_main_queue(),^{
      if(![a respondsToSelector:@selector(socketFD)]){ ev(@"error open %@",b); return; }
      chan=a; fd=[chan socketFD]; ev(@"opened mtu=%d",[chan outgoingMTU]);
      int mine=fd; dispatch_source_t s=dispatch_source_create(DISPATCH_SOURCE_TYPE_READ,mine,0,dispatch_get_main_queue()); src=s;
      dispatch_source_set_event_handler(s,^{ uint8_t b[8192]; ssize_t n=recv(mine,b,sizeof b,MSG_DONTWAIT); if(n>0) ev(@"rx %@",hx(b,n)); else if(n==0){ dispatch_source_cancel(s); if(fd==mine) fd=-1; ev(@"eof"); } });
      dispatch_resume(s); }); }];
    [peer setDisconnectL2CAPCallback:^(id a,id b){ dispatch_async(dispatch_get_main_queue(),^{ fd=-1; ev(@"closed %@",b); }); }];
    [peer openL2CAPChannel:0x1001]; ev(@"opening"); }
  else if([c isEqual:@"close"]){ [peer closeL2CAPChannel:0x1001]; ev(@"closing"); }
  else if([c isEqual:@"tx"] && p.count>1){ NSString*h=p[1]; NSMutableData*d=[NSMutableData new]; for(NSUInteger i=0;i+1<h.length;i+=2){ uint8_t x=strtoul([h substringWithRange:NSMakeRange(i,2)].UTF8String,NULL,16); [d appendBytes:&x length:1]; } ssize_t n=fd>=0?send(fd,d.bytes,d.length,0):-1; ev(@"sent %zd",n); }
  else if([c isEqual:@"quit"]) exit(0);
}
int main(void){ @autoreleasepool {
  signal(SIGPIPE,SIG_IGN); [NSApplication sharedApplication]; [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
  int s=socket(AF_UNIX,SOCK_STREAM,0); struct sockaddr_un a={.sun_family=AF_UNIX}; strcpy(a.sun_path,SOCK); unlink(SOCK); umask(077); if(bind(s,(void*)&a,sizeof a)||listen(s,1)) return 1;
  dispatch_source_t ls=dispatch_source_create(DISPATCH_SOURCE_TYPE_READ,s,0,dispatch_get_main_queue());
  dispatch_source_set_event_handler(ls,^{ int n=accept(s,NULL,NULL); if(n<0) return; if(csrc) dispatch_source_cancel(csrc); cl=n; inb=[NSMutableData new];
    dispatch_source_t c=dispatch_source_create(DISPATCH_SOURCE_TYPE_READ,n,0,dispatch_get_main_queue()); csrc=c;
    dispatch_source_set_event_handler(c,^{ char b[8192]; ssize_t k=recv(n,b,sizeof b,MSG_DONTWAIT); if(k<=0){ dispatch_source_cancel(c); return; } [inb appendBytes:b length:k];
      for(;;){ const char*q=inb.bytes; const char*e=memchr(q,'\n',inb.length); if(!e) break; NSString*l=[[NSString alloc] initWithBytes:q length:e-q encoding:4]; [inb replaceBytesInRange:NSMakeRange(0,e-q+1) withBytes:NULL length:0]; if(l.length) cmd(l); } });
    dispatch_source_set_cancel_handler(c,^{ if(cl==n) cl=-1; close(n); }); dispatch_resume(c); ev(@"hello"); });
  dispatch_resume(ls); [NSApp run]; } }
