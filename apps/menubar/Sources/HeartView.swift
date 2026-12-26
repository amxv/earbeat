import AppKit

/// The top of the menu: the current value and the last ten minutes. It draws itself and exists only
/// while the menu is open, which costs far less than SwiftUI.
final class HeartView: NSView {
    private static let inset: CGFloat = 14
    var model: HeartModel { didSet { refresh() } }

    init(model: HeartModel) {
        self.model = model
        super.init(frame: NSRect(x: 0, y: 0, width: 280, height: 148))
        setAccessibilityElement(true)
        setAccessibilityRole(.staticText)
        refresh()
    }

    @available(*, unavailable) required init?(coder: NSCoder) { nil }

    override var isFlipped: Bool { true }

    private func refresh() {
        needsDisplay = true
        setAccessibilityValue(model.bpm.map { "\($0) beats per minute" } ?? model.message)
    }

    override func draw(_ dirtyRect: NSRect) {
        let width = bounds.width - 2 * Self.inset
        drawHeader(in: NSRect(x: Self.inset, y: 10, width: width, height: 44))
        let samples = model.recent
        drawChart(samples, in: NSRect(x: Self.inset, y: 64, width: width, height: 42))
        drawSummary(samples, in: NSRect(x: Self.inset, y: 114, width: width, height: 16))
    }

    private func drawHeader(in area: NSRect) {
        guard let bpm = model.bpm else {
            let text = NSAttributedString(string: model.message, attributes: [
                .font: NSFont.systemFont(ofSize: 13),
                .foregroundColor: model.state == .off ? NSColor.secondaryLabelColor : NSColor.labelColor,
            ])
            let height = text.boundingRect(with: area.size, options: .usesLineFragmentOrigin).height
            text.draw(in: NSRect(x: area.minX, y: area.midY - height / 2, width: area.width, height: height + 1))
            return
        }
        let system = NSFont.monospacedDigitSystemFont(ofSize: 42, weight: .semibold)
        let font = system.fontDescriptor.withDesign(.rounded).flatMap { NSFont(descriptor: $0, size: 42) } ?? system
        let value = NSAttributedString(string: "\(bpm)", attributes: [.font: font, .foregroundColor: NSColor.labelColor])
        let unitFont = NSFont.systemFont(ofSize: 13, weight: .medium)
        let unit = NSAttributedString(string: "BPM", attributes: [
            .font: unitFont, .foregroundColor: NSColor.secondaryLabelColor,
        ])
        let top = area.midY - value.size().height / 2
        value.draw(at: NSPoint(x: area.minX, y: top))
        unit.draw(at: NSPoint(x: area.minX + value.size().width + 5, y: top + font.ascender - unitFont.ascender))
    }

    private func drawChart(_ samples: ArraySlice<HeartModel.Sample>, in area: NSRect) {
        NSColor.separatorColor.setFill()
        NSRect(x: area.minX, y: area.maxY - 1, width: area.width, height: 1).fill()

        guard let first = samples.first, let last = samples.last,
              let low = samples.lazy.map(\.bpm).min(), let high = samples.lazy.map(\.bpm).max() else { return }
        let middle = (Double(low) + Double(high)) / 2
        // At least 20 BPM tall, so that a resting heart doesn't look dramatic.
        let half = max((Double(high) - Double(low)) / 2, 10)
        // Starts at two minutes wide, then grows to the whole window.
        let span = min(max(last.time - first.time, 120), HeartModel.window)
        func point(_ sample: HeartModel.Sample) -> NSPoint {
            NSPoint(
                x: area.minX + area.width * (1 - (last.time - sample.time) / span),
                y: area.minY + 3 + (area.height - 8) * (1 - (Double(sample.bpm) - middle + half) / (2 * half))
            )
        }
        let line = NSBezierPath()
        line.lineWidth = 1.5
        line.lineCapStyle = .round
        line.lineJoinStyle = .round
        var previous = -Double.infinity
        for sample in samples {
            // Leave gaps where there were no readings.
            if sample.time - previous < 6 { line.line(to: point(sample)) } else { line.move(to: point(sample)) }
            previous = sample.time
        }
        NSColor.systemRed.set()
        line.stroke()
        let end = point(last)
        NSBezierPath(ovalIn: NSRect(x: end.x - 4.5, y: end.y - 2.5, width: 5, height: 5)).fill()
    }

    private func drawSummary(_ samples: ArraySlice<HeartModel.Sample>, in area: NSRect) {
        func draw(_ text: String, at position: CGFloat) {
            let text = NSAttributedString(string: text, attributes: [
                .font: NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .regular),
                .foregroundColor: NSColor.secondaryLabelColor,
            ])
            text.draw(at: NSPoint(x: area.minX + (area.width - text.size().width) * position, y: area.minY))
        }
        guard let low = samples.lazy.map(\.bpm).min(), let high = samples.lazy.map(\.bpm).max() else {
            draw("The last 10 minutes appear here", at: 0)
            return
        }
        let total = samples.reduce(0) { $0 + Int($1.bpm) }
        draw("Low \(low)", at: 0)
        draw("Average \(Int((Double(total) / Double(samples.count)).rounded()))", at: 0.5)
        draw("High \(high)", at: 1)
    }
}
