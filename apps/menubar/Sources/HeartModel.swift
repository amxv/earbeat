import Foundation

/// What the menu bar and the menu show.
final class HeartModel: ObservableObject {
    struct Sample {
        let date: Date
        let bpm: Int
    }

    static let window: TimeInterval = 10 * 60

    @Published private(set) var state = EngineMessage.State.off
    @Published private(set) var message = "Starting"
    @Published private(set) var monitoring = false
    @Published private(set) var bpm: Int?
    @Published private(set) var samples: [Sample] = []

    func update(_ update: EngineMessage, at now: Date = Date()) {
        if let state = update.state {
            self.state = state
            message = update.message ?? ""
            monitoring = update.monitoring ?? false
            bpm = update.bpm
        } else if let bpm = update.bpm {
            self.bpm = bpm
            samples.append(Sample(date: now, bpm: bpm))
            samples.removeAll { now.timeIntervalSince($0.date) > Self.window }
        }
    }
}
