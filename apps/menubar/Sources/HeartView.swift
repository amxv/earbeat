import SwiftUI

/// The top of the menu: the current value and the last ten minutes.
struct HeartView: View {
    static let size = NSSize(width: 280, height: 148)
    @ObservedObject var model: HeartModel

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            header.frame(height: 44)
            HeartChart(samples: model.samples).frame(height: 42)
            summary
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .frame(width: Self.size.width, height: Self.size.height)
    }

    @ViewBuilder private var header: some View {
        if let bpm = model.bpm {
            HStack(alignment: .firstTextBaseline, spacing: 5) {
                Text("\(bpm)")
                    .font(.system(size: 42, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                Text("BPM")
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(.secondary)
            }
            .accessibilityElement(children: .combine)
        } else {
            Text(model.message)
                .font(.system(size: 13))
                .foregroundStyle(model.state == .off ? .secondary : .primary)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxHeight: .infinity, alignment: .center)
        }
    }

    private var summary: some View {
        let values = model.samples.map(\.bpm)
        return HStack {
            if let low = values.min(), let high = values.max() {
                Text("Low \(low)")
                Spacer()
                Text("Average \(Int((Double(values.reduce(0, +)) / Double(values.count)).rounded()))")
                Spacer()
                Text("High \(high)")
            } else {
                Text("The last 10 minutes appear here")
            }
        }
        .font(.system(size: 11))
        .monospacedDigit()
        .foregroundStyle(.secondary)
        .frame(height: 14)
    }
}

private struct HeartChart: View {
    let samples: [HeartModel.Sample]

    var body: some View {
        Canvas { context, size in
            var base = Path()
            base.move(to: CGPoint(x: 0, y: size.height - 0.5))
            base.addLine(to: CGPoint(x: size.width, y: size.height - 0.5))
            context.stroke(base, with: .color(.secondary.opacity(0.25)), lineWidth: 1)

            guard let last = samples.last, let first = samples.first else { return }
            let values = samples.map { Double($0.bpm) }
            let middle = (values.min()! + values.max()!) / 2
            // At least 20 BPM tall, so that a resting heart doesn't look dramatic.
            let half = max((values.max()! - values.min()!) / 2, 10)
            // Starts at two minutes wide, then grows to the whole window.
            let span = min(max(last.date.timeIntervalSince(first.date), 120), HeartModel.window)
            func point(_ sample: HeartModel.Sample) -> CGPoint {
                CGPoint(
                    x: size.width * (1 - last.date.timeIntervalSince(sample.date) / span),
                    y: 3 + (size.height - 8) * (1 - (Double(sample.bpm) - middle + half) / (2 * half))
                )
            }
            var line = Path()
            var previous: Date?
            for sample in samples {
                // Leave gaps where there were no readings.
                if let previous, sample.date.timeIntervalSince(previous) < 6 {
                    line.addLine(to: point(sample))
                } else {
                    line.move(to: point(sample))
                }
                previous = sample.date
            }
            context.stroke(line, with: .color(.red), style: StrokeStyle(lineWidth: 1.5, lineCap: .round, lineJoin: .round))
            let end = point(last)
            context.fill(Path(ellipseIn: CGRect(x: end.x - 4.5, y: end.y - 2.5, width: 5, height: 5)), with: .color(.red))
        }
        .accessibilityHidden(true)
    }
}
