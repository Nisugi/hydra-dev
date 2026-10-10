import Foundation
import os

/// Hydra running inside the app (`libhydra_ios.a`, `hydra.h`): the table,
/// every character's session and the web page, served to this phone alone.
/// Started the first time the player plays on this phone, and kept running
/// while the app is; told when the app leaves the screen and comes back.
enum HydraCore {
    /// Hydra's messages, in the system log: Console.app's `dev.hydrafe.core`.
    static let logger = Logger(subsystem: "dev.hydrafe.core", category: "hydra")

    /// How a start went: the page Hydra serves here, or why it did not
    /// start.
    enum Started: Sendable {
        case serving(HydraStore.Saved)
        case failed(String)
    }

    /// Whether Hydra has been started in this run of the app.
    @MainActor private(set) static var started = false

    /// Where Hydra keeps what it keeps: Application Support/hydra, made the
    /// first time.
    static func folder() throws -> URL {
        let support = try FileManager.default.url(
            for: .applicationSupportDirectory,
            in: .userDomainMask,
            appropriateFor: nil,
            create: true
        )
        let folder = support.appendingPathComponent("hydra", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }

    /// Start Hydra, off the main thread, and answer the page it serves here
    /// (its address and pairing); a second start answers the same. Or why
    /// it did not start.
    @MainActor
    static func start() async -> Started {
        let result = await Task.detached(priority: .userInitiated) { () -> Started in
            hydra_log_to(hydraLog)
            let folder: URL
            do {
                folder = try HydraCore.folder()
            } catch {
                return .failed("Hydra has no folder to keep its data in: \(error.localizedDescription)")
            }
            guard let reply = hydra_start(folder.path) else {
                return .failed("Hydra said nothing as it started.")
            }
            defer { hydra_string_free(reply) }
            let said = String(cString: reply)
            guard let data = said.data(using: .utf8),
                  let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            else { return .failed("Hydra's answer did not read: \(said)") }
            if let why = json["error"] as? String {
                return .failed(why)
            }
            guard let url = json["url"] as? String,
                  let parts = URLComponents(string: url),
                  let port = parts.port,
                  let pairing = parts.fragment?
                  .split(separator: "&")
                  .first(where: { $0.hasPrefix("pairing=") })?
                  .dropFirst("pairing=".count)
            else { return .failed("Hydra's page has no address: \(said)") }
            return .serving(HydraStore.Saved(
                id: "here",
                name: "This phone",
                host: "127.0.0.1",
                port: port,
                pairing: String(pairing)
            ))
        }.value
        if case .serving = result {
            started = true
        }
        return result
    }

    /// The app is leaving the screen: Hydra is told, when it runs.
    @MainActor
    static func asleep() {
        if started { hydra_asleep() }
    }

    /// The app is on the screen again: Hydra is told, when it runs.
    @MainActor
    static func awake() {
        if started { hydra_awake() }
    }
}

/// Each line Hydra writes, into the system log. A plain C function: it
/// holds nothing of its own.
private let hydraLog: @convention(c) (UnsafePointer<CChar>?) -> Void = { line in
    guard let line else { return }
    HydraCore.logger.info("\(String(cString: line), privacy: .public)")
}
