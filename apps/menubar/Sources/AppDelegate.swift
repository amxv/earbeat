import AppKit
import SwiftUI

final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private let menu = NSMenu()
    private var status: NSStatusItem!
    private var checkInProgress = false
    private var updating = false
    private var automaticUpdates = false
    private var relaunching = false
    // Capture the RUNNING version immediately: on-disk Info.plist may later change.
    private let launchVersion = Bundle.main.object(forInfoDictionaryKey: versionKey) as? String ?? "unknown"
    private var versionTimer: Timer?
    private let model = HeartModel()
    private lazy var engine = Engine { [weak self] message in
        self?.model.update(message)
        self?.showStatus()
    }
    private lazy var monitorItem = makeItem("Start Monitoring", #selector(toggleMonitoring), "heart")
    private lazy var settingsItem = makeItem("Open Bluetooth Settings…", #selector(openBluetoothSettings), "gear")
    private lazy var automaticItem = makeItem("Automatic Updates (Daily)", #selector(toggleAutomaticUpdates), "arrow.clockwise")
    private lazy var loginItem = makeItem("Launch at Login", #selector(toggleLogin), "power")
    private lazy var checkItem = makeItem("Check for Updates…", #selector(checkUpdates), "arrow.down.circle")
    private lazy var versionItem: NSMenuItem = {
        let item = NSMenuItem(title: "\(product) v\(launchVersion)", action: nil, keyEquivalent: "")
        item.isEnabled = false
        return item
    }()

    func applicationDidFinishLaunching(_ notification: Notification) {
        status = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        status.button?.font = .monospacedDigitSystemFont(ofSize: NSFont.menuBarFont(ofSize: 0).pointSize, weight: .regular)
        status.button?.imagePosition = .imageLeading
        menu.delegate = self
        menu.autoenablesItems = false
        let heart = NSMenuItem()
        let view = NSHostingView(rootView: HeartView(model: model))
        view.frame = NSRect(origin: .zero, size: HeartView.size)
        heart.view = view
        menu.addItem(heart)
        menu.addItem(.separator())
        menu.addItem(monitorItem)
        menu.addItem(settingsItem)
        menu.addItem(.separator())
        menu.addItem(checkItem)
        menu.addItem(makeItem("Open Documentation", #selector(openDocumentation), "book"))
        menu.addItem(.separator())
        menu.addItem(automaticItem)
        menu.addItem(loginItem)
        menu.addItem(versionItem)
        menu.addItem(.separator())
        menu.addItem(makeItem("Quit \(product)", #selector(quit), "xmark.circle"))
        status.menu = menu
        refreshPreferences()
        showStatus()
        engine.launch()
        versionTimer = Timer.scheduledTimer(withTimeInterval: 60, repeats: true) { [weak self] _ in
            self?.relaunchIfUpdated()
        }
    }

    func applicationWillTerminate(_ notification: Notification) {
        versionTimer?.invalidate()
    }

    private func showStatus() {
        let symbol: String
        switch model.state {
        case .live: symbol = "heart.fill"
        case .waiting, .connecting, .warmingUp, .noSignal, .notWorn: symbol = "heart"
        case .off: symbol = "heart.slash"
        case .notPaired, .denied, .failed: symbol = "exclamationmark.triangle"
        }
        let spoken = model.bpm.map { "\($0) beats per minute" } ?? model.message
        let image = NSImage(systemSymbolName: symbol, accessibilityDescription: spoken)
        image?.isTemplate = true
        status.button?.image = image
        status.button?.title = model.bpm.map { " \($0)" } ?? ""
        status.button?.toolTip = "\(product): \(spoken)"
        monitorItem.title = model.monitoring ? "Stop Monitoring" : "Start Monitoring"
        settingsItem.isHidden = model.state != .denied
    }

    @objc private func toggleMonitoring() { engine.setMonitoring(!model.monitoring) }

    @objc private func openBluetoothSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Bluetooth") {
            NSWorkspace.shared.open(url)
        }
    }

    func menuWillOpen(_ menu: NSMenu) {
        relaunchIfUpdated()
        refreshPreferences()
    }

    private func makeItem(_ title: String, _ selector: Selector, _ symbol: String) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: selector, keyEquivalent: "")
        item.target = self
        item.image = NSImage(systemSymbolName: symbol, accessibilityDescription: title)
        item.image?.isTemplate = true
        return item
    }

    private func alert(_ title: String, _ message: String) {
        let panel = NSAlert()
        panel.messageText = title
        panel.informativeText = message.trimmingCharacters(in: .whitespacesAndNewlines)
        panel.addButton(withTitle: "OK")
        NSApp.activate(ignoringOtherApps: true)
        panel.runModal()
    }

    private func refreshPreferences() {
        loginItem.state = launchesAtLogin ? .on : .off
        runCLI(["auto-update", "status"]) { [weak self] result in
            guard let self else { return }
            if result.code == 0 {
                self.automaticUpdates = result.output.contains("on (every 24 hours)")
                self.automaticItem.state = self.automaticUpdates ? .on : .off
            }
        }
    }

    @objc private func toggleAutomaticUpdates() {
        let selected = automaticUpdates ? "off" : "on"
        automaticItem.isEnabled = false
        runCLI(["auto-update", selected]) { [weak self] result in
            guard let self else { return }
            self.automaticItem.isEnabled = true
            if result.code != 0 { self.alert("Couldn't change automatic updates", result.output) }
            self.refreshPreferences()
        }
    }

    @objc private func toggleLogin() {
        do {
            try setLaunchAtLogin(!launchesAtLogin)
            refreshPreferences()
        } catch {
            alert("Couldn't change login startup", error.localizedDescription)
        }
    }

    @objc private func checkUpdates() {
        guard !checkInProgress && !updating else { return }
        checkInProgress = true
        checkItem.isEnabled = false
        runCLI(["upgrade", "--check"]) { [weak self] result in
            guard let self else { return }
            self.checkInProgress = false
            self.checkItem.isEnabled = true
            guard result.code == 0 else {
                self.alert("Couldn't check for updates", result.output)
                return
            }
            guard result.output.contains("Update available.") else {
                self.alert("Up to date", result.output)
                return
            }
            let prompt = NSAlert()
            prompt.messageText = "New \(product) version available"
            prompt.informativeText = result.output
            prompt.addButton(withTitle: "Upgrade")
            prompt.addButton(withTitle: "Later")
            NSApp.activate(ignoringOtherApps: true)
            if prompt.runModal() == .alertFirstButtonReturn {
                self.updating = true
                runCLI(["upgrade"]) { [weak self] updated in
                    guard let self else { return }
                    self.updating = false
                    if updated.code != 0 { self.alert("Upgrade failed", updated.output) }
                    else { self.relaunchIfUpdated() }
                }
            }
        }
    }

    @objc private func openDocumentation() {
        if let url = URL(string: "https://earbeat.ashray.xyz/docs/") { NSWorkspace.shared.open(url) }
    }

    @objc private func quit() { NSApp.terminate(nil) }

    private func relaunchIfUpdated() {
        guard !relaunching && !updating else { return }
        let infoURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Info.plist")
        guard let contents = NSDictionary(contentsOf: infoURL),
              let installed = contents[versionKey] as? String,
              installed != launchVersion else { return }

        // A tiny independent helper waits for this process's lock to close.
        // LaunchServices can otherwise bring the old application to the front.
        let helper = Process()
        helper.executableURL = URL(fileURLWithPath: "/bin/sh")
        helper.arguments = [
            "-c",
            "for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do kill -0 \"$1\" 2>/dev/null || break; sleep 0.1; done; exec /usr/bin/open -n -g \"$2\" --args --after-upgrade",
            "earbeat-relaunch", String(getpid()), Bundle.main.bundleURL.path
        ]
        helper.standardInput = FileHandle.nullDevice
        helper.standardOutput = FileHandle.nullDevice
        helper.standardError = FileHandle.nullDevice
        do {
            try helper.run()
            relaunching = true
            NSApp.terminate(nil)
        } catch {
            NSLog("Couldn't relaunch the updated menu bar app: %@", error.localizedDescription)
        }
    }
}
