import UserNotifications

/// Opens a push to phone before its banner shows: Apple delivers "Hydra: A
/// trigger fired." with the alert sealed beside it, and this puts the
/// character's name and the trigger's words in its place. What it opened is
/// kept in the notification, so a tap opens that character.
final class NotificationService: UNNotificationServiceExtension {
    private var handler: ((UNNotificationContent) -> Void)?
    private var shown: UNMutableNotificationContent?

    override func didReceive(
        _ request: UNNotificationRequest,
        withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void
    ) {
        handler = contentHandler
        guard let content = request.content.mutableCopy() as? UNMutableNotificationContent else {
            contentHandler(request.content)
            return
        }
        shown = content
        if let sealed = content.userInfo["sealed"] as? String,
           let alert = PushSeal.open(sealed)
        {
            content.title = alert.title
            content.body = alert.body
            // One character's pushes stack together.
            content.threadIdentifier = "\(alert.game):\(alert.character)"
            var info = content.userInfo
            info["desktop"] = alert.desktop
            info["game"] = alert.game
            info["character"] = alert.character
            content.userInfo = info
        }
        contentHandler(content)
    }

    /// Out of time: what was made so far is shown, else Apple's words.
    override func serviceExtensionTimeWillExpire() {
        if let handler, let shown {
            handler(shown)
        }
    }
}
