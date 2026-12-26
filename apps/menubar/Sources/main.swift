import AppKit
import Darwin
import Foundation
import ServiceManagement

// open -n -g deliberately starts a fresh instance after a bundle replacement.
// A lock avoids duplicate menu icons while an earlier process exits.
private final class SingleInstanceLock {
    private let descriptor: Int32

    init?() {
        let file = Darwin.open("/tmp/earbeat-menubar-\(getuid()).lock", O_CREAT | O_RDWR, 0o600)
        guard file >= 0 else { return nil }
        guard flock(file, LOCK_EX | LOCK_NB) == 0 else {
            Darwin.close(file)
            return nil
        }
        descriptor = file
    }

    deinit { Darwin.close(descriptor) }
}

if CommandLine.arguments.contains("--version") {
    print("\(product) \(Bundle.main.object(forInfoDictionaryKey: versionKey) as? String ?? "unknown")")
    exit(0)
}
if CommandLine.arguments.contains("--check") {
    guard FileManager.default.isExecutableFile(atPath: cliURL().path) else {
        fputs("The CLI is missing from the app\n", stderr)
        exit(1)
    }
    print("The menu bar app and its CLI are ready")
    exit(0)
}

// Lets scripts and agents set the same preference as the menu item.
if let flag = CommandLine.arguments.firstIndex(of: "--launch-at-login") {
    let value = CommandLine.arguments.dropFirst(flag + 1).first ?? "status"
    do {
        switch value {
        case "on": try setLaunchAtLogin(true)
        case "off": try setLaunchAtLogin(false)
        case "status": break
        default:
            fputs("Usage: --launch-at-login on|off|status\n", stderr)
            exit(2)
        }
    } catch {
        fputs("Couldn't change login startup: \(error.localizedDescription)\n", stderr)
        exit(1)
    }
    if SMAppService.mainApp.status == .requiresApproval {
        print("Launch at login: waiting for approval in System Settings > General > Login Items")
        exit(value == "on" ? 1 : 0)
    }
    print("Launch at login: \(launchesAtLogin ? "on" : "off")")
    exit(0)
}

guard let singleton = SingleInstanceLock() else { exit(0) }
let application = NSApplication.shared
application.setActivationPolicy(.accessory)
let delegate = AppDelegate()
application.delegate = delegate
withExtendedLifetime(singleton) { application.run() }
