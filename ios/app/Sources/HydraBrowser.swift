import Foundation
import Network

/// The computers running Hydra announcing themselves on the home network (`_hydra._tcp`), as
/// they come and go, each with where its page is once that is known.
@MainActor
final class HydraBrowser: ObservableObject {
    /// One Hydra heard on the network.
    struct Heard: Identifiable, Equatable {
        /// As it announces itself: "Hydra on DESKTOP-AB12C".
        var name: String
        /// Where its page is, once resolved.
        var host: String?
        var port: Int?

        var id: String { name }
    }

    @Published private(set) var heard: [Heard] = []
    /// Why no Hydra can be heard, when the system says: most often that
    /// the app may not look on the local network.
    @Published private(set) var trouble: String?

    private var browser: NWBrowser?
    /// A brief connection to each Hydra being resolved, by name.
    private var resolving: [String: NWConnection] = [:]

    /// Start listening for computers running Hydra; the first time, the system asks the
    /// player whether the app may look on the local network.
    func start() {
        guard browser == nil else { return }
        let browser = NWBrowser(for: .bonjour(type: "_hydra._tcp", domain: nil), using: .tcp)
        browser.stateUpdateHandler = { [weak self] state in
            Task { @MainActor in self?.browsing(state) }
        }
        browser.browseResultsChangedHandler = { [weak self] results, _ in
            Task { @MainActor in self?.found(results) }
        }
        browser.start(queue: .main)
        self.browser = browser
    }

    /// Stop listening, as the list leaves the screen.
    func stop() {
        browser?.cancel()
        browser = nil
        for connection in resolving.values {
            connection.cancel()
        }
        resolving = [:]
    }

    private func browsing(_ state: NWBrowser.State) {
        switch state {
        case .ready:
            trouble = nil
        case let .waiting(error), let .failed(error):
            trouble = Self.said(error)
        default:
            break
        }
    }

    private static func said(_ error: NWError) -> String {
        // The system's answer when the player has not let the app look on
        // the local network (kDNSServiceErr_PolicyDenied).
        if case let .dns(code) = error, code == -65570 {
            return "Hydra may not look on your local network: turn on Local Network for Hydra in Settings."
        }
        return "Computers running Hydra cannot be looked for: \(error.localizedDescription)"
    }

    private func found(_ results: Set<NWBrowser.Result>) {
        var names: [String] = []
        for result in results {
            guard case let .service(name, _, _, _) = result.endpoint else { continue }
            names.append(name)
            if !heard.contains(where: { $0.name == name }) {
                heard.append(Heard(name: name))
            }
            let resolved = heard.first(where: { $0.name == name })?.host != nil
            if !resolved, resolving[name] == nil {
                resolve(name, at: result.endpoint)
            }
        }
        // Gone from the network: gone from the list.
        heard.removeAll { !names.contains($0.name) }
        heard.sort { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
        for (name, connection) in resolving where !names.contains(name) {
            connection.cancel()
            resolving[name] = nil
        }
    }

    /// Where the computer `name` announced at `endpoint` is: a connection is
    /// opened to it and let go of once the system has said where it went.
    private func resolve(_ name: String, at endpoint: NWEndpoint) {
        let connection = NWConnection(to: endpoint, using: .tcp)
        connection.stateUpdateHandler = { [weak self] state in
            Task { @MainActor in self?.resolved(name, connection, state) }
        }
        resolving[name] = connection
        connection.start(queue: .main)
    }

    private func resolved(_ name: String, _ connection: NWConnection, _ state: NWConnection.State) {
        switch state {
        case .ready:
            if case let .hostPort(host, port) = connection.currentPath?.remoteEndpoint,
               let at = Self.address(host),
               let index = heard.firstIndex(where: { $0.name == name })
            {
                heard[index].host = at
                heard[index].port = Int(port.rawValue)
            }
            connection.cancel()
            resolving[name] = nil
        case .failed, .waiting:
            // Tried again when the network next says what it has.
            connection.cancel()
            resolving[name] = nil
        default:
            break
        }
    }

    /// `host` as the page's address takes it; `nil` for an address only
    /// good on one interface (IPv6 link-local), which a page address
    /// cannot carry.
    private static func address(_ host: NWEndpoint.Host) -> String? {
        switch host {
        case let .ipv4(address):
            return "\(address)".split(separator: "%").first.map(String.init)
        case let .ipv6(address):
            let said = "\(address)"
            return said.lowercased().hasPrefix("fe80") ? nil : said.split(separator: "%").first.map(String.init)
        case let .name(name, _):
            return name
        @unknown default:
            return nil
        }
    }
}
