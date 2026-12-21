import SwiftUI
import UIKit

/// The host app: two screens of Rover's companions drawn by Inuit, and the
/// events they report to this app.
@main
struct InuitHostApp: App {
    init() {
        setvbuf(stdout, nil, _IONBF, 0)
    }

    var body: some Scene {
        // A phone screen is 844 points tall. The window holds two of them side
        // by side, with the log of events to their right.
        WindowGroup {
            HostScreen()
                .environment(\.colorScheme, .light)
                .frame(minWidth: 1180, minHeight: 940)
        }
        .defaultSize(width: 1180, height: 940)
    }
}

/// The screens and the log of their events.
struct HostScreen: View {
    @StateObject private var log = Log()

    var body: some View {
        HStack(alignment: .top, spacing: 16) {
            InuitScreen(screen: "CompanionScreen", data: Log.data("context"), onEvent: log.receive)
                .frame(width: 390, height: 844)
            InuitScreen(screen: "PairingScreen", data: Log.data("pairing"), onEvent: log.receive)
                .frame(width: 390, height: 844)
            EventLog(lines: log.lines)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .padding(16)
        .background(Color(white: 0.93))
    }
}

/// The events the screens reported, the last first.
@MainActor
final class Log: ObservableObject {
    @Published var lines: [String] = []

    /// Receives one JSON object on one line from Inuit, on the main thread.
    func receive(_ line: String) {
        lines.insert(line, at: 0)
    }

    /// The data a screen starts with, read from the bundle.
    static func data(_ name: String) -> Data {
        let url = Bundle.main.url(forResource: name, withExtension: "json")!
        return try! Data(contentsOf: url)
    }
}

struct EventLog: View {
    let lines: [String]

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Events reported to the app")
                .font(.headline)
            Text("One JSON object on one line for each tap and each change in a field.")
                .font(.caption)
                .foregroundStyle(.secondary)
            ScrollView {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                        Text(line)
                            .font(.system(size: 11, design: .monospaced))
                            .textSelection(.enabled)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }
}
