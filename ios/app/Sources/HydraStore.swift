import Foundation
import Security

/// The connections this phone has paired with, kept in the Keychain as one item
/// holding a JSON list: on this device only, never in a backup, readable
/// once the phone has been unlocked after starting.
enum HydraStore {
    /// The page's port unless its Hydra's settings choose another.
    static let defaultPort = 8040

    /// One saved Hydra.
    struct Saved: Codable, Equatable, Identifiable, Sendable {
        /// A handle of the app's own, stable across changes of address.
        var id: String
        /// As shown in the list: the name the computer announces itself by
        /// ("Hydra on DESKTOP-AB12C"), or what the player typed.
        var name: String
        var host: String
        var port: Int
        /// The pairing code the Hydra's hub showed.
        var pairing: String

        init(id: String = UUID().uuidString, name: String, host: String, port: Int, pairing: String) {
            self.id = id
            self.name = name
            self.host = host
            self.port = port
            self.pairing = pairing
        }

        /// The page's address with its pairing and the app's mark, as the
        /// page reads them: `#pairing=…&app=1`.
        var pageURL: URL? {
            pageURL(opening: nil)
        }

        /// `pageURL`, naming a character to open once the hub lists it
        /// (`&open=GS3:Nisugi`): a push to phone tapped. `tap` counts the
        /// taps, so each is a new address and the page loads again, though
        /// the last tap named the same character.
        func pageURL(opening: String?, tap: Int = 0) -> URL? {
            // A bare IPv6 address is bracketed so the address parses.
            let at = host.contains(":") && !host.hasPrefix("[") ? "[\(host)]" : host
            var url = "http://\(at):\(port)/#app=1"
            if !pairing.isEmpty {
                url += "&pairing=\(pairing)"
            }
            if let opening,
               let named = opening.addingPercentEncoding(withAllowedCharacters: .alphanumerics.union(CharacterSet(charactersIn: ":")))
            {
                url += "&open=\(named)&tap=\(tap)"
            }
            return URL(string: url)
        }
    }

    private static let item: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: "dev.hydrafe.hydras",
        kSecAttrAccount as String: "hydras",
    ]

    /// Every saved Hydra, the first saved first.
    static func list() -> [Saved] {
        guard let data = read(),
              let saved = try? JSONDecoder().decode([Saved].self, from: data)
        else { return [] }
        return saved
    }

    /// Save `hydra`, or take it in place of the one saved under the same
    /// name or at the same address: a connection scanned again, or moved to
    /// another address, is the same entry with what is new.
    static func save(_ hydra: Saved) {
        var saved = list()
        if let at = saved.firstIndex(where: { $0.name == hydra.name || sameAddress($0, hydra) }) {
            var kept = hydra
            kept.id = saved[at].id
            saved[at] = kept
        } else {
            saved.append(hydra)
        }
        write(saved)
    }

    /// Forget the connection saved as `id`; what is left.
    @discardableResult
    static func forget(id: String) -> [Saved] {
        var saved = list()
        saved.removeAll { $0.id == id }
        write(saved)
        return saved
    }

    private static func sameAddress(_ a: Saved, _ b: Saved) -> Bool {
        a.host.caseInsensitiveCompare(b.host) == .orderedSame && a.port == b.port
    }

    private static func read() -> Data? {
        var query = item
        query[kSecReturnData as String] = true
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess else { return nil }
        return found as? Data
    }

    private static func write(_ saved: [Saved]) {
        SecItemDelete(item as CFDictionary)
        // Nothing saved leaves no item behind.
        guard !saved.isEmpty, let data = try? JSONEncoder().encode(saved) else { return }
        var add = item
        add[kSecValueData as String] = data
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(add as CFDictionary, nil)
        if status != errSecSuccess {
            NSLog("HydraFE: the saved connections could not be kept: \(status)")
        }
    }
}
