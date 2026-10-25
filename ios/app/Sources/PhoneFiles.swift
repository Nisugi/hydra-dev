import Foundation
import WebKit

/// What the phone keeps as its own for the page, whichever Hydra it is on:
/// its buttons, its wheel, how the page is laid out, and its copy of the
/// highlights, to carry between computers. Each is a JSON
/// file in Application Support/phone, written by the page through the
/// `hydra` message handler and handed to every page as it loads, as
/// `window.hydraPhone`.
enum PhoneFiles {
    /// What may be kept, each its own file.
    static let kinds = ["buttons", "wheel", "ui", "highlights"]

    /// The name the page posts its saves to.
    static let handler = "hydra"

    /// The folder, made the first time.
    static func folder() throws -> URL {
        let support = try FileManager.default.url(
            for: .applicationSupportDirectory,
            in: .userDomainMask,
            appropriateFor: nil,
            create: true
        )
        let folder = support.appendingPathComponent("phone", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }

    private static func file(_ kind: String) throws -> URL {
        try folder().appendingPathComponent("\(kind).json", isDirectory: false)
    }

    /// What is kept as `kind`; `nil` with nothing.
    static func read(_ kind: String) -> String? {
        guard kinds.contains(kind), let file = try? file(kind) else { return nil }
        return try? String(contentsOf: file, encoding: .utf8)
    }

    /// Keep `text` as `kind`.
    static func write(_ kind: String, _ text: String) {
        guard kinds.contains(kind) else { return }
        do {
            try text.write(to: try file(kind), atomically: true, encoding: .utf8)
        } catch {
            NSLog("HydraFE: the phone's \(kind) could not be kept: \(error.localizedDescription)")
        }
    }

    /// The script run as a page starts: `window.hydraPhone`, each kind's
    /// text or null.
    static func script() -> WKUserScript {
        var kept: [String: Any] = [:]
        for kind in kinds {
            kept[kind] = read(kind) ?? NSNull()
        }
        let json = (try? JSONSerialization.data(withJSONObject: kept))
            .flatMap { String(data: $0, encoding: .utf8) } ?? "{}"
        return WKUserScript(
            source: "window.hydraPhone = \(json);",
            injectionTime: .atDocumentStart,
            forMainFrameOnly: true
        )
    }

    /// Give the page what is kept, and take what it saves.
    static func attach(to controller: WKUserContentController) {
        controller.addUserScript(script())
        controller.add(Bridge(), name: handler)
    }

    /// The page's saves: `{ kind, text }` each, kept, and the script for
    /// the next load made again so it carries the new text.
    private final class Bridge: NSObject, WKScriptMessageHandler {
        func userContentController(
            _ controller: WKUserContentController,
            didReceive message: WKScriptMessage
        ) {
            guard message.name == PhoneFiles.handler,
                  let body = message.body as? [String: Any],
                  let kind = body["kind"] as? String,
                  let text = body["text"] as? String
            else { return }
            PhoneFiles.write(kind, text)
            controller.removeAllUserScripts()
            controller.addUserScript(PhoneFiles.script())
            controller.addUserScript(Push.script())
        }
    }
}
