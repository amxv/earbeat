import Foundation

/// What the menu bar and the menu show.
struct HeartModel {
    struct Sample {
        let time: TimeInterval
        let bpm: UInt8
    }

    static let window: TimeInterval = 10 * 60

    private(set) var state = EngineMessage.State.off
    private(set) var message = "Starting"
    private(set) var monitoring = false
    private(set) var bpm: Int?
    private(set) var samples: [Sample] = []

    mutating func update(_ update: EngineMessage, at now: TimeInterval = Date.timeIntervalSinceReferenceDate) {
        if let state = update.state {
            self.state = state
            message = update.message ?? ""
            monitoring = update.monitoring ?? false
            bpm = update.bpm
        } else if let bpm = update.bpm {
            self.bpm = bpm
            samples.append(Sample(time: now, bpm: UInt8(clamping: bpm)))
            // Drops a minute at a time instead of moving the whole list every second.
            if let first = samples.first, now - first.time > Self.window + 60 {
                samples.removeAll { now - $0.time > Self.window }
            }
        }
    }

    /// The samples to show: those within the window.
    var recent: ArraySlice<Sample> {
        guard let last = samples.last else { return [] }
        return samples.drop { last.time - $0.time > Self.window }
    }
}
