import CryptoKit
import Foundation
import Security
import UserNotifications

/// Opens what a Host sealed for this phone (docs/research/mobile-product-definition.md
/// §7.5) and shows it in place of the relay's placeholder. The relay and
/// Apple carry only the sealed notice; the key is the one this phone gave
/// that Host, kept in the Keychain's App Group access group, which the app
/// and this extension share.
final class NotificationService: UNNotificationServiceExtension {
  override func didReceive(
    _ request: UNNotificationRequest, withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void
  ) {
    let content = (request.content.mutableCopy() as? UNMutableNotificationContent) ?? UNMutableNotificationContent()
    if let maris = request.content.userInfo["maris"] as? [String: Any],
      let sealed = maris["notice"] as? String,
      let notice = Notice.open(sealed)
    {
      content.title = notice.hostName
      content.body = notice.line
      content.threadIdentifier = notice.hostRef
      // What the app opens when the notification is tapped.
      content.userInfo["hostRef"] = notice.hostRef
      content.userInfo["itemId"] = notice.itemId
    }
    contentHandler(content)
  }
}

/// `PushNoticeV1` (maris-companion `push.rs`).
struct Notice: Decodable {
  let kind: String
  let agent: String?
  let place: String?
  let hostName: String
  let hostRef: String
  let itemId: String
  let at: Int64

  static let group = "group.dev.localfirst.maris.companion"
  static let version: UInt8 = 1
  static let aad = Data("maris-companion-notice-v1".utf8)

  /// Tries each Host's key: a notice opens under the one it was sealed for,
  /// and a notice for a Host this phone no longer knows opens under none.
  static func open(_ sealed: String) -> Notice? {
    guard sealed.count <= 2048, let bytes = Data(base64Encoded: sealed), bytes.count > 1 + 12 + 16,
      bytes.first == version,
      let stored = storedKeys(),
      let keys = try? JSONDecoder().decode([String: String].self, from: stored)
    else { return nil }
    let body = bytes.dropFirst()
    guard let nonce = try? ChaChaPoly.Nonce(data: body.prefix(12)) else { return nil }
    let rest = body.dropFirst(12)
    guard let box = try? ChaChaPoly.SealedBox(nonce: nonce, ciphertext: rest.dropLast(16), tag: rest.suffix(16)) else {
      return nil
    }
    for (hostRef, encoded) in keys {
      guard let key = Data(base64Encoded: encoded), key.count == 32,
        let opened = try? ChaChaPoly.open(box, using: SymmetricKey(data: key), authenticating: aad),
        let notice = try? JSONDecoder().decode(Notice.self, from: opened),
        notice.hostRef == hostRef
      else { continue }
      return notice
    }
    return nil
  }

  /// Each Host's notification key (JSON, by HostRef), as the app keeps it:
  /// in the Keychain, or in the shared folder where a build before that
  /// left it and the app has not started since.
  static func storedKeys() -> Data? {
    let query: [String: Any] = [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: "dev.localfirst.maris.companion",
      kSecAttrAccount as String: "notice-keys",
      kSecAttrAccessGroup as String: group,
      kSecReturnData as String: true,
      kSecMatchLimit as String: kSecMatchLimitOne,
    ]
    var item: CFTypeRef?
    if SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess, let data = item as? Data {
      return data
    }
    guard let folder = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) else { return nil }
    return try? Data(contentsOf: folder.appendingPathComponent("notice-keys.json"))
  }

  /// The line the phone shows; `PushNoticeV1::line` says the same.
  var line: String {
    let who = agent ?? "An Agent"
    let what: String
    switch kind {
    case "request": what = "\(who) asks to run here"
    case "approval": what = "\(who) waits for your approval"
    case "finished": what = "\(who) finished"
    case "failed": what = "\(who) failed"
    case "unknown": what = "\(who) ended; Maris cannot tell how"
    case "shared": what = "Something was sent to this phone"
    default: what = "Something needs you"
    }
    if let place = place { return "\(what) in \(place) · \(hostName)" }
    return "\(what) · \(hostName)"
  }
}
