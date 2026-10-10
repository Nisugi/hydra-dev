import SwiftUI

/// What the app shows: the list of Hydras, or one Hydra's page.
@MainActor
final class Model: ObservableObject {
    enum Shown: Equatable {
        case list
        /// Hydra starting on this phone.
        case starting
        case page(HydraStore.Saved)
    }

    @Published private(set) var shown: Shown = .list
    /// Why Hydra did not start on this phone, to say.
    @Published var trouble: String?
    @Published private(set) var saved: [HydraStore.Saved] = HydraStore.list()
    let browser = HydraBrowser()

    /// Show `hydra`'s page.
    func open(_ hydra: HydraStore.Saved) {
        guard hydra.pageURL != nil else { return }
        shown = .page(hydra)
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

    /// Forget the Hydra saved as `id`.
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

struct ContentView: View {
    @StateObject private var model = Model()

    var body: some View {
        ZStack {
            Color(uiColor: WebViewContainer.background).ignoresSafeArea()
            switch model.shown {
            case .list:
                PickerView(model: model, browser: model.browser)
            case .starting:
                ProgressView("Starting Hydra…")
                    .tint(PickerView.accent)
            case let .page(hydra):
                if let url = hydra.pageURL {
                    WebViewContainer(url: url, host: hydra.host, onAppLink: { model.appLink($0) })
                        .ignoresSafeArea()
                }
            }
        }
        .preferredColorScheme(.dark)
        .alert(
            "Hydra did not start",
            isPresented: Binding(get: { model.trouble != nil }, set: { if !$0 { model.trouble = nil } })
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(model.trouble ?? "")
        }
    }
}
