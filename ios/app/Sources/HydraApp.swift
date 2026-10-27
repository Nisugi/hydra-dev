import SwiftUI
import UIKit

/// HydraFE: the web page of Hydra running on a computer on the home
/// network, or of Hydra run by the app itself, in a window of its own on
/// the phone.
///
/// The page's connection lives in the web view. iOS freezes the app soon
/// after it leaves the screen; the system often keeps the connection open
/// meanwhile, and the page connects again the moment it is shown if not.
/// The one help the app can give is the ~30 s the system grants an app
/// that asks as it leaves, so a quick switch to another app costs nothing.
@main
struct HydraApp: App {
    /// Apple's push token, and notifications shown and tapped (`Push`).
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate
    @Environment(\.scenePhase) private var scenePhase
    @State private var grace: UIBackgroundTaskIdentifier = .invalid

    var body: some Scene {
        WindowGroup {
            ContentView()
        }
        .onChange(of: scenePhase) { phase in
            switch phase {
            case .background:
                HydraCore.asleep()
                beginGrace()
            case .active:
                endGrace()
                HydraCore.awake()
            default:
                break
            }
        }
    }

    private func beginGrace() {
        endGrace()
        grace = UIApplication.shared.beginBackgroundTask(withName: "hydra-linger") {
            // Out of time: ended at once, or the system ends the app.
            endGrace()
        }
    }

    private func endGrace() {
        guard grace != .invalid else { return }
        UIApplication.shared.endBackgroundTask(grace)
        grace = .invalid
    }
}
