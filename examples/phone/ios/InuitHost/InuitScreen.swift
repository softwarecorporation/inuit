import SwiftUI
import UIKit

/// One screen drawn by Inuit, in a view of this app.
///
/// The app gives Inuit one of its views, the screen and its data, and a
/// callback for the events. It forwards no touch and no key: the view of
/// Inuit receives them itself.
struct InuitScreen: UIViewControllerRepresentable {
    /// The name of the `.inui` file in the bundle.
    let screen: String
    /// The data the screen starts with, as one JSON object.
    let data: Data
    /// Receives one JSON object on one line for each event.
    let onEvent: (String) -> Void

    func makeUIViewController(context: Context) -> ScreenViewController {
        ScreenViewController(screen: screen, data: data, onEvent: onEvent)
    }

    func updateUIViewController(_ controller: ScreenViewController, context: Context) {
        controller.fit()
    }
}

final class ScreenViewController: UIViewController {
    private let name: String
    private let source: Data
    private let data: Data
    private let onEvent: (String) -> Void
    /// The screen Inuit draws, for as long as the view shows it.
    private var inuit: OpaquePointer?

    init(screen: String, data: Data, onEvent: @escaping (String) -> Void) {
        name = screen
        source = try! Data(contentsOf: Bundle.main.url(forResource: screen, withExtension: "inui")!)
        self.data = data
        self.onEvent = onEvent
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .white

        // The fonts of Rover: Geist Sans and Geist Mono, each in one variable
        // file that gives every weight.
        let sans = try! Data(contentsOf: Bundle.main.url(forResource: "Geist[wght]", withExtension: "ttf")!)
        let mono = try! Data(contentsOf: Bundle.main.url(forResource: "GeistMono[wght]", withExtension: "ttf")!)
        var fonts = inuit_fonts()

        // The callback Inuit calls for each event. It reaches this controller
        // through the pointer given as `user`.
        let event: inuit_event_fn = { user, line, length in
            guard let user, let line else { return }
            let text = String(decoding: UnsafeBufferPointer(start: line, count: length), as: UTF8.self)
            Unmanaged<ScreenViewController>.fromOpaque(user).takeUnretainedValue().onEvent(text)
        }

        var reason = [CChar](repeating: 0, count: 512)
        sans.withUnsafeBytes { sans in
            mono.withUnsafeBytes { mono in
                fonts.sans = inuit_font(file: sans.bindMemory(to: UInt8.self).baseAddress, length: sans.count, face: 0)
                fonts.mono = inuit_font(file: mono.bindMemory(to: UInt8.self).baseAddress, length: mono.count, face: 0)
                source.withUnsafeBytes { source in
                    inuit = inuit_ios_attach(
                        Unmanaged.passUnretained(view).toOpaque(), frame,
                        source.bindMemory(to: UInt8.self).baseAddress, source.count,
                        &fonts, event, Unmanaged.passUnretained(self).toOpaque(),
                        &reason, reason.count)
                }
            }
        }
        guard let screen = inuit else {
            print("inuit-host: Inuit could not show \(name): \(String(cString: reason))")
            return
        }
        let code = data.withUnsafeBytes { bytes in
            inuit_ios_set_data(screen, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
        }
        print("inuit-host: \(name) attached, and its first data returned \(code)")
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        fit()
    }

    /// Tells Inuit where the screen is drawn, in points of this view.
    func fit() {
        guard let screen = inuit else { return }
        inuit_ios_set_frame(screen, frame)
    }

    private var frame: inuit_rect {
        let bounds = view.bounds
        return inuit_rect(x: Float(bounds.minX), y: Float(bounds.minY), width: Float(bounds.width), height: Float(bounds.height))
    }

    deinit {
        inuit_ios_detach(inuit)
    }
}
