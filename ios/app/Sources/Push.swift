import Foundation
import UIKit
import UserNotifications
import WebKit

/// Push to phone, the app's side: Apple's permission and device token, the
/// pairing handed to each page (`window.hydraPush`), which desktop each
/// page is, and a push tapped opening its character.
///
/// The page pairs over its own socket each time it connects
/// (`push_pair`), and says which desktop it is (`push_paired`) through the
/// `hydraPush` message handler. A push names its desktop by that id; the
/// app keeps each id's address, so a tap opens that desktop's page.
enum Push {
    /// The name the page posts its desktop's id to.
    static let handler = "hydraPush"

    /// Told when the device token comes or changes: each page is handed it.
    static let changed = Notification.Name("HydraPushChanged")

    /// Told when a push is tapped: `desktop`, `game` and `character`.
    static let opened = Notification.Name("HydraPushOpened")

    private static let tokenKey = "pushDeviceToken"
    private static let desktopsKey = "pushDesktops"

    /// A push tapped before the app's view was there to take it: taken by
    /// the view as it appears.
    @MainActor static var pending: [String: String]?

    /// Apple's sandbox: a build run from Xcode. TestFlight and the App Store
    /// are signed for production.
    static var sandbox: Bool {
        #if DEBUG
            return true
        #else
            return false
        #endif
    }

    /// The device token, hex; `nil` before Apple gives one.
    static var token: String? {
        UserDefaults.standard.string(forKey: tokenKey)
    }

    /// Ask to show notifications, the first time; register with Apple when
    /// allowed.
    static func ask() {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { granted, _ in
            guard granted else { return }
            DispatchQueue.main.async {
                UIApplication.shared.registerForRemoteNotifications()
            }
        }
    }

    /// Register with Apple again at each start when already allowed: the
    /// token can change.
    static func registerIfAllowed() {
        UNUserNotificationCenter.current().getNotificationSettings { settings in
            guard settings.authorizationStatus == .authorized
                || settings.authorizationStatus == .provisional
            else { return }
            DispatchQueue.main.async {
                UIApplication.shared.registerForRemoteNotifications()
            }
        }
    }

    /// Apple gave `token`.
    static func got(token: Data) {
        let hex = token.map { String(format: "%02x", $0) }.joined()
        guard hex != Push.token else { return }
        UserDefaults.standard.set(hex, forKey: tokenKey)
        NotificationCenter.default.post(name: changed, object: nil)
    }

    /// What a page sends to pair; `nil` before a token, or with no key.
    static func pairing() -> [String: Any]? {
        guard let token, let key = PushSeal.keyMadeIfNone() else { return nil }
        return [
            "device": token,
            "sandbox": sandbox,
            "name": UIDevice.current.name,
            "key": PushSeal.encoded(key),
        ]
    }

    /// `pairing()` as JSON, or `null`.
    static func pairingJSON() -> String {
        guard let pairing = pairing(),
              let data = try? JSONSerialization.data(withJSONObject: pairing),
              let json = String(data: data, encoding: .utf8)
        else { return "null" }
        return json
    }

    /// The script run as a page starts: `window.hydraPush`.
    static func script() -> WKUserScript {
        WKUserScript(
            source: "window.hydraPush = \(pairingJSON());",
            injectionTime: .atDocumentStart,
            forMainFrameOnly: true
        )
    }

    /// Give the page the pairing, and take which desktop it is.
    static func attach(to controller: WKUserContentController) {
        controller.addUserScript(script())
        controller.add(Bridge(), name: handler)
    }

    /// Each desktop's address, by its id: `host:port`.
    private static func desktops() -> [String: String] {
        UserDefaults.standard.dictionary(forKey: desktopsKey) as? [String: String] ?? [:]
    }

    /// The page at `url` is the desktop `desktop`.
    static func paired(desktop: String, at url: URL?) {
        guard let url, let host = url.host else { return }
        var kept = desktops()
        kept[desktop] = "\(host.lowercased()):\(url.port ?? HydraStore.defaultPort)"
        UserDefaults.standard.set(kept, forKey: desktopsKey)
    }

    /// The saved connection that is `desktop`, if one is.
    static func saved(for desktop: String) -> HydraStore.Saved? {
        guard let place = desktops()[desktop] else { return nil }
        return HydraStore.list().first { "\($0.host.lowercased()):\($0.port)" == place }
    }

    /// The page saying which desktop it is: `{ desktop }`.
    private final class Bridge: NSObject, WKScriptMessageHandler {
        func userContentController(
            _ controller: WKUserContentController,
            didReceive message: WKScriptMessage
        ) {
            guard message.name == Push.handler,
                  let body = message.body as? [String: Any],
                  let desktop = body["desktop"] as? String
            else { return }
            Push.paired(desktop: desktop, at: message.frameInfo.request.url ?? message.webView?.url)
        }
    }
}

/// The app's delegate, for what only one can be told: Apple's device token,
/// and a notification shown or tapped.
final class AppDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        UNUserNotificationCenter.current().delegate = self
        Push.registerIfAllowed()
        return true
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        Push.got(token: deviceToken)
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        NSLog("HydraFE: no push token: \(error.localizedDescription)")
    }

    /// A push while the app is open still shows its banner.
    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        completionHandler([.banner, .list, .sound])
    }

    /// A push tapped: its character opened, on its desktop.
    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        let info = response.notification.request.content.userInfo
        var opened: [String: String] = [:]
        if let desktop = info["desktop"] as? String {
            opened["desktop"] = desktop
            opened["game"] = info["game"] as? String ?? ""
            opened["character"] = info["character"] as? String ?? ""
        } else if let sealed = info["sealed"] as? String, let alert = PushSeal.open(sealed) {
            // The extension had no time to open it.
            opened = ["desktop": alert.desktop, "game": alert.game, "character": alert.character]
        }
        Task { @MainActor in
            if !opened.isEmpty {
                Push.pending = opened
                NotificationCenter.default.post(name: Push.opened, object: nil)
            }
            completionHandler()
        }
    }
}
