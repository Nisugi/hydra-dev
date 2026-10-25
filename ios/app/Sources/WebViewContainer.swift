import SwiftUI
import UIKit
import WebKit

/// The Hydra's page, edge to edge. The page keeps clear of the notch and
/// the home bar itself (`env(safe-area-inset-*)`) and of the keyboard
/// (`--vvh`), so the view adds no insets of its own.
struct WebViewContainer: UIViewRepresentable {
    let url: URL
    /// The Hydra's host: its pages are browsed here; every other page goes
    /// to Safari.
    let host: String
    /// A `hydra://` link the page followed, for the app to act on.
    let onAppLink: @MainActor (URL) -> Void

    /// The page's own background, behind it while it loads.
    static let background = UIColor(red: 0x0D / 255.0, green: 0x11 / 255.0, blue: 0x15 / 255.0, alpha: 1)

    func makeCoordinator() -> Coordinator {
        Coordinator()
    }

    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.allowsInlineMediaPlayback = true
        // A highlight's sound plays without a tap first.
        config.mediaTypesRequiringUserActionForPlayback = []
        // What the page keeps (its layout, its settings) lasts; its pairing
        // comes in the address each time, so nothing is lost if the system
        // clears it.
        config.websiteDataStore = .default()
        // The phone's own buttons, wheel and layout, handed to the page
        // and kept as it saves them (`PhoneFiles`).
        PhoneFiles.attach(to: config.userContentController)
        // Push to phone's pairing, handed to the page, and which desktop
        // it is, kept (`Push`).
        Push.attach(to: config.userContentController)

        let webView = WKWebView(frame: .zero, configuration: config)
        webView.navigationDelegate = context.coordinator
        webView.uiDelegate = context.coordinator
        webView.isOpaque = false
        webView.backgroundColor = Self.background
        webView.scrollView.backgroundColor = Self.background
        webView.scrollView.contentInsetAdjustmentBehavior = .never
        webView.scrollView.bounces = false
        // WebKit scrolls this view to show a focused field over the
        // keyboard; the page is sized to what is shown already, so such a
        // scroll only pushes it off the top. The coordinator undoes it.
        webView.scrollView.delegate = context.coordinator
        webView.allowsBackForwardNavigationGestures = false
        #if DEBUG
            // Safari's Web Inspector, from a Mac the phone is paired with.
            if #available(iOS 16.4, *) {
                webView.isInspectable = true
            }
        #endif
        context.coordinator.loaded = url
        context.coordinator.host = host.lowercased()
        context.coordinator.onAppLink = onAppLink
        context.coordinator.watchPush(webView)
        webView.load(URLRequest(url: url))
        return webView
    }

    func updateUIView(_ webView: WKWebView, context: Context) {
        context.coordinator.host = host.lowercased()
        context.coordinator.onAppLink = onAppLink
        // Called on every change of the app's state: loaded again only for
        // a new address. The coordinator keeps the address as given, since
        // the page takes its pairing out of the one shown.
        guard context.coordinator.loaded != url else { return }
        let previous = context.coordinator.loaded
        context.coordinator.loaded = url
        // A load that differs only after the `#` is taken by WebKit as a
        // move within the page, and the page does not start again: such a
        // load goes by way of a blank page.
        if Self.differsOnlyByFragment(previous, url) {
            webView.load(URLRequest(url: URL(string: "about:blank")!))
            DispatchQueue.main.async {
                if context.coordinator.loaded == url {
                    webView.load(URLRequest(url: url))
                }
            }
        } else {
            webView.load(URLRequest(url: url))
        }
    }

    /// Whether `a` and `b` are the same page and differ only after the `#`.
    private static func differsOnlyByFragment(_ a: URL?, _ b: URL) -> Bool {
        guard let a,
              let ca = URLComponents(url: a, resolvingAgainstBaseURL: false),
              let cb = URLComponents(url: b, resolvingAgainstBaseURL: false)
        else { return false }
        return ca.scheme == cb.scheme
            && ca.host == cb.host
            && ca.port == cb.port
            && ca.path == cb.path
            && ca.query == cb.query
            && ca.fragment != cb.fragment
    }

    final class Coordinator: NSObject, WKNavigationDelegate, WKUIDelegate, UIScrollViewDelegate {
        var loaded: URL?
        var host = ""
        var onAppLink: (@MainActor (URL) -> Void)?
        private var pushWatch: NSObjectProtocol?

        deinit {
            if let pushWatch {
                NotificationCenter.default.removeObserver(pushWatch)
            }
        }

        /// A push token that comes after the page has: handed to the page
        /// now, and to every page loaded after.
        func watchPush(_ webView: WKWebView) {
            pushWatch = NotificationCenter.default.addObserver(
                forName: Push.changed, object: nil, queue: .main
            ) { [weak webView] _ in
                guard let webView else { return }
                let controller = webView.configuration.userContentController
                controller.removeAllUserScripts()
                controller.addUserScript(PhoneFiles.script())
                controller.addUserScript(Push.script())
                webView.evaluateJavaScript("window.hydraPushSet && window.hydraPushSet(\(Push.pairingJSON()));")
            }
        }

        /// The page never scrolls as a whole (its parts scroll in their own
        /// boxes), so an offset here is WebKit making room for the
        /// keyboard: undone before it is drawn.
        func scrollViewDidScroll(_ scrollView: UIScrollView) {
            if scrollView.contentOffset != .zero {
                scrollView.contentOffset = .zero
            }
        }

        /// `hydra://` links are the app's; the Hydra's own pages stay here;
        /// any other page (a link the game sent) opens in Safari.
        func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationAction: WKNavigationAction,
            decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
        ) {
            guard let url = navigationAction.request.url else {
                decisionHandler(.allow)
                return
            }
            if url.scheme == "hydra" {
                let act = onAppLink
                Task { @MainActor in act?(url) }
                decisionHandler(.cancel)
                return
            }
            let web = ["http", "https"].contains(url.scheme ?? "")
            if !web || url.host?.lowercased() == host {
                decisionHandler(.allow)
            } else {
                UIApplication.shared.open(url)
                decisionHandler(.cancel)
            }
        }

        /// A page asked for in a new window has nowhere to go here: Safari
        /// shows it.
        func webView(
            _ webView: WKWebView,
            createWebViewWith configuration: WKWebViewConfiguration,
            for navigationAction: WKNavigationAction,
            windowFeatures: WKWindowFeatures
        ) -> WKWebView? {
            if let url = navigationAction.request.url {
                UIApplication.shared.open(url)
            }
            return nil
        }
    }
}
