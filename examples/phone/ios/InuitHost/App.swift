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
        // The window opens wide enough for both screens side by side, and a
        // narrower window, as a phone in portrait is, shows one screen at a time.
        WindowGroup {
            HostScreen()
                .environment(\.colorScheme, .light)
                // The window opens at the size of both screens side by side and can be made narrower, as a phone in portrait is.
                .frame(minWidth: 620, idealWidth: 1180, maxWidth: .infinity, minHeight: 620, idealHeight: 940, maxHeight: .infinity)
        }
        .defaultSize(width: 1180, height: 940)
    }
}

/// A screen of Rover that the app shows: the names of its `.inui` file and of
/// the JSON file it starts with, in the bundle.
enum RoverScreen: String, CaseIterable {
    case companion = "CompanionScreen"
    case pairing = "PairingScreen"

    /// How the control of the narrow layout names it.
    var title: String {
        self == .pairing ? "Pairing" : "Companion"
    }

    /// The name of the JSON file that holds the data the screen starts with.
    var data: String {
        self == .pairing ? "pairing" : "context"
    }
}

/// The screens and the log of their events: side by side where the window is
/// wide enough, and one at a time above the log where it is not.
struct HostScreen: View {
    @StateObject private var log = Log()
    @State private var shown: RoverScreen = .companion

    var body: some View {
        // Both screens fit side by side in a window at least 1180 points wide.
        // A narrower window, as a phone in portrait is, shows one screen at a
        // time above the log.
        GeometryReader { bounds in
            if bounds.size.width >= 1180 {
                wide
            } else {
                narrow
            }
        }
        .background(Color(white: 0.93))
    }

    private var wide: some View {
        HStack(alignment: .top, spacing: 16) {
            ForEach(RoverScreen.allCases, id: \.self) { screen in
                InuitScreen(screen: screen.rawValue, data: Log.data(screen.data), onEvent: log.receive)
                    .frame(width: 390, height: 844)
            }
            EventLog(lines: log.lines)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .padding(16)
    }

    private var narrow: some View {
        ScrollView {
            VStack(spacing: 16) {
                Picker("Screen", selection: $shown) {
                    ForEach(RoverScreen.allCases, id: \.self) { screen in
                        Text(screen.title).tag(screen)
                    }
                }
                .pickerStyle(.segmented)
                // A screen of its own for each choice, so that the screen is shown again when the choice changes.
                InuitScreen(screen: shown.rawValue, data: Log.data(shown.data), onEvent: log.receive)
                    .id(shown)
                    .frame(height: 844)
                EventLog(lines: log.lines)
                    .frame(minHeight: 240)
            }
            .padding(16)
        }
    }
}

/// The events the screens reported, the last first.
@MainActor
final class Log: ObservableObject {
    @Published var lines: [String] = []

    /// Receives one JSON object on one line from Inuit, on the main thread. It is shown in the log and written to the output of the app.
    func receive(_ line: String) {
        lines.insert(line, at: 0)
        print("inuit-host: event \(line)")
    }

    /// The data a screen starts with, read from the bundle. With `-rows 24` on
    /// the command line, the companion screen has that many rows, so that it is
    /// longer than the window and a drag can scroll it.
    static func data(_ name: String) -> Data {
        let url = Bundle.main.url(forResource: name, withExtension: "json")!
        let data = try! Data(contentsOf: url)
        let arguments = CommandLine.arguments
        guard name == "context", let at = arguments.firstIndex(of: "-rows"), at + 1 < arguments.count, let rows = Int(arguments[at + 1]) else { return data }
        var json = try! JSONSerialization.jsonObject(with: data) as! [String: Any]
        let items = json["items"] as! [[String: Any]]
        json["items"] = (0..<rows).map { index -> [String: Any] in
            var item = items[index % items.count]
            item["id"] = index
            item["label"] = "\(item["label"] ?? "") \(index + 1)"
            return item
        }
        return try! JSONSerialization.data(withJSONObject: json)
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
