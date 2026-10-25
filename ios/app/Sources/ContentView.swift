import SwiftUI
import UIKit

/// What the app shows: the list of connections, or one connection's page.
@MainActor
final class Model: ObservableObject {
    enum Shown: Equatable {
        case list
        /// Hydra starting on this phone.
        case starting
        /// A connection's page; with a character to open, a push tapped,
        /// and which tap it was.
        case page(HydraStore.Saved, opening: String? = nil, tap: Int = 0)
    }

    @Published private(set) var shown: Shown = .list
    /// Why Hydra did not start on this phone, to say.
    @Published var trouble: String?
    @Published private(set) var saved: [HydraStore.Saved] = HydraStore.list()
    let browser = HydraBrowser()
    /// Pushes tapped so far: each opens its character, though the page
    /// may already show the address the last one did.
    private var taps = 0

    /// Show `hydra`'s page.
    func open(_ hydra: HydraStore.Saved) {
        guard hydra.pageURL != nil else { return }
        shown = .page(hydra)
        // Asked once a connection is in use, not at the first start.
        Push.ask()
    }

    /// A push tapped: its desktop's page, opening its character; the list
    /// when the desktop is not one saved here.
    func openPushed(_ opened: [String: String]) {
        guard let desktop = opened["desktop"], let hydra = Push.saved(for: desktop) else {
            showList()
            return
        }
        let character = "\(opened["game"] ?? ""):\(opened["character"] ?? "")"
        taps += 1
        shown = .page(hydra, opening: character, tap: taps)
    }

    /// Keep `hydra`, and show its page.
    func pair(_ hydra: HydraStore.Saved) {
        HydraStore.save(hydra)
        saved = HydraStore.list()
        open(saved.first(where: { $0.name == hydra.name }) ?? hydra)
    }

    /// Play on this phone: Hydra started here (once), and its page shown,
    /// where a character is logged in.
    func playHere() {
        shown = .starting
        Task {
            switch await HydraCore.start() {
            case let .serving(here):
                shown = .page(here)
            case let .failed(why):
                trouble = why
                shown = .list
            }
        }
    }

    /// Forget the connection saved as `id`.
    func forget(id: String) {
        saved = HydraStore.forget(id: id)
    }

    /// Back to the list.
    func showList() {
        saved = HydraStore.list()
        shown = .list
    }

    /// A `hydra://` link the page followed: `hydra://hydras` is the way
    /// back to the list.
    func appLink(_ url: URL) {
        guard url.scheme == "hydra" else { return }
        switch url.host {
        case "hydras":
            showList()
        default:
            break
        }
    }
}

/// The setting that keeps the screen from turning itself off while a
/// character's page is showing: iOS closes a frozen app's game connections
/// once the screen is off.
let keepScreenOnKey = "keepScreenOn"

struct ContentView: View {
    @StateObject private var model = Model()
    @AppStorage(keepScreenOnKey) private var keepScreenOn = true

    var body: some View {
        ZStack {
            Color(uiColor: WebViewContainer.background).ignoresSafeArea()
            switch model.shown {
            case .list:
                PickerView(model: model, browser: model.browser)
            case .starting:
                ProgressView("Starting Hydra…")
                    .tint(PickerView.accent)
            case let .page(hydra, opening, tap):
                if let url = hydra.pageURL(opening: opening, tap: tap) {
                    WebViewContainer(url: url, host: hydra.host, onAppLink: { model.appLink($0) })
                        .ignoresSafeArea()
                }
            }
        }
        .preferredColorScheme(.dark)
        .onAppear {
            stayAwake()
            takePushed()
        }
        .onReceive(NotificationCenter.default.publisher(for: Push.opened)) { _ in takePushed() }
        .onChange(of: model.shown) { _ in stayAwake() }
        .onChange(of: keepScreenOn) { _ in stayAwake() }
        .alert(
            "Hydra did not start",
            isPresented: Binding(get: { model.trouble != nil }, set: { if !$0 { model.trouble = nil } })
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(model.trouble ?? "")
        }
    }

    /// A push tapped, taken once: its character opened.
    private func takePushed() {
        guard let opened = Push.pending else { return }
        Push.pending = nil
        model.openPushed(opened)
    }

    /// The screen kept on while a page shows and the setting says so; left
    /// to Auto-Lock otherwise. iOS goes by Auto-Lock whenever another app
    /// is in front.
    private func stayAwake() {
        let onPage: Bool
        if case .page = model.shown {
            onPage = true
        } else {
            onPage = false
        }
        UIApplication.shared.isIdleTimerDisabled = keepScreenOn && onPage
    }
}
