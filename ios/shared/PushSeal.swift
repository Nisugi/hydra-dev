import CryptoKit
import Foundation
import Security

/// Push to phone's sealing, shared by the app and its notification
/// extension: the phone's key, kept in a Keychain group both can read, and
/// a sealed alert opened with it.
///
/// A desktop Hydra seals each alert with this phone's key (ChaCha20-Poly1305,
/// as `ChaChaPoly.SealedBox` lays it out: nonce, ciphertext, tag), so the
/// relay and Apple see only "Hydra". The key is made the first time the app
/// pairs for push, and handed to each desktop as it pairs.
enum PushSeal {
    /// The Keychain group the app and the extension share: the team's prefix
    /// and the group named in both targets' entitlements.
    static let group = "37YA6ZBNY2.dev.hydrafe.shared"

    private static let item: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: "dev.hydrafe.push",
        kSecAttrAccount as String: "key",
        kSecAttrAccessGroup as String: group,
    ]

    /// What a desktop seals: the banner, and whose it is.
    struct Alert: Codable, Equatable {
        var title: String
        var body: String
        var character: String
        var game: String
        var desktop: String
    }

    /// The phone's key; `nil` before one is made.
    static func key() -> SymmetricKey? {
        var query = item
        query[kSecReturnData as String] = true
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess,
              let data = found as? Data, data.count == 32
        else { return nil }
        return SymmetricKey(data: data)
    }

    /// The phone's key, made and kept the first time.
    static func keyMadeIfNone() -> SymmetricKey? {
        if let key = key() {
            return key
        }
        let key = SymmetricKey(size: .bits256)
        var add = item
        add[kSecValueData as String] = key.withUnsafeBytes { Data($0) }
        // Read by the extension while the phone is locked, once it has been
        // unlocked since it started; never in a backup.
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(add as CFDictionary, nil)
        guard status == errSecSuccess else {
            NSLog("HydraFE: the push key could not be kept: \(status)")
            return nil
        }
        return key
    }

    /// The key as a desktop takes it: base64.
    static func encoded(_ key: SymmetricKey) -> String {
        key.withUnsafeBytes { Data($0) }.base64EncodedString()
    }

    /// `sealed`, as a desktop sealed it for this phone; `nil` when it is not.
    static func open(_ sealed: String) -> Alert? {
        guard let key = key(),
              let boxed = Data(base64Encoded: sealed),
              let box = try? ChaChaPoly.SealedBox(combined: boxed),
              let plain = try? ChaChaPoly.open(box, using: key)
        else { return nil }
        return try? JSONDecoder().decode(Alert.self, from: plain)
    }
}
