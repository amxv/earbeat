import Foundation

/// One line from the engine. src/wire.rs defines the format.
struct EngineMessage: Decodable {
    enum State: String, Decodable {
        case off, waiting, connecting, live, denied, failed
        case notPaired = "not_paired"
        case warmingUp = "warming_up"
        case noSignal = "no_signal"
        case notWorn = "not_worn"
    }

    let type: String
    let state: State?
    let monitoring: Bool?
    let message: String?
    let bpm: Int?
}

/// Runs `earbeat engine` for as long as the app is open. The engine sees its input end when the app
/// quits, even after a crash, and then gives the AirPods session back by itself.
@MainActor
final class Engine {
    private static let monitoringKey = "monitoring"
    private let received: (EngineMessage) -> Void
    private var input: FileHandle?
    private var pending = Data()

    init(received: @escaping (EngineMessage) -> Void) {
        self.received = received
        UserDefaults.standard.register(defaults: [Self.monitoringKey: true])
    }

    func launch() {
        let process = Process()
        let output = Pipe()
        let commands = Pipe()
        process.executableURL = cliURL()
        process.arguments = ["engine"]
        process.standardInput = commands
        process.standardOutput = output
        output.fileHandleForReading.readabilityHandler = { [weak self] handle in
            let data = handle.availableData
            if data.isEmpty { handle.readabilityHandler = nil }
            DispatchQueue.main.async { self?.read(data) }
        }
        process.terminationHandler = { [weak self] _ in
            DispatchQueue.main.asyncAfter(deadline: .now() + 2) { self?.launch() }
        }
        pending = Data()
        started = false
        do {
            try process.run()
            input = commands.fileHandleForWriting
            // Picks up where the user left it, but never pulls the AirPods from another device.
            if UserDefaults.standard.bool(forKey: Self.monitoringKey) { send("resume") }
        } catch {
            NSLog("Couldn't start the engine: %@", error.localizedDescription)
        }
    }

    func setMonitoring(_ on: Bool) { send(on ? "start" : "stop") }

    private func send(_ command: String) {
        try? input?.write(contentsOf: Data((command + "\n").utf8))
    }

    private func read(_ data: Data) {
        pending.append(data)
        while let end = pending.firstIndex(of: 0x0A) {
            let line = pending[pending.startIndex..<end]
            pending.removeSubrange(pending.startIndex...end)
            guard let message = try? JSONDecoder().decode(EngineMessage.self, from: Data(line)) else { continue }
            // The first status is always off. Only a change the user made is worth keeping.
            if let monitoring = message.monitoring, started || monitoring {
                started = true
                UserDefaults.standard.set(monitoring, forKey: Self.monitoringKey)
            }
            received(message)
        }
    }

    private var started = false
}
