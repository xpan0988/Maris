import AVFoundation
import CoreImage
import CryptoKit
import LocalAuthentication
import Security
import PhotosUI
import UniformTypeIdentifiers
import Tauri
import UIKit
import UserNotifications
import WebKit

/// The App Group the app and its notification extension share: the
/// extension reads the notification keys there.
let sharedGroup = "group.dev.localfirst.maris.companion"
/// The Keychain service the phone's secrets are kept under.
let keychainService = "dev.localfirst.maris.companion"
/// The Secure Enclave Companion key's tag.
let enclaveTag = Data("dev.localfirst.maris.companion.key".utf8)

/// Why the phone could not do something, said for the user.
struct Refusal: Error {
  let message: String
  /// The user did not confirm it is them, as opposed to a key that failed.
  var declined = false
  init(_ message: String, declined: Bool = false) {
    self.message = message
    self.declined = declined
  }
}

/// The Companion app's native pieces. The app's Rust calls them through the
/// plugin handle; the page cannot.
class MarisNativePlugin: Plugin {
  private var scanning: Invoke?
  private var scanner: UIViewController?
  /// Waiting for APNs to answer `registerForRemoteNotifications`.
  fileprivate static var tokenWaiters: [(String?, String?) -> Void] = []
  /// The notification the user last tapped (its Host and item), until the
  /// app takes it.
  private var tapped: [String: String]?

  override func load(webview: WKWebView) {
    UNUserNotificationCenter.current().delegate = self
    MarisNativePlugin.installTokenHooks()
    let center = NotificationCenter.default
    center.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in
      // A few seconds for the app's Rust to close its links before iOS
      // suspends the app.
      let application = UIApplication.shared
      var task = UIBackgroundTaskIdentifier.invalid
      task = application.beginBackgroundTask(withName: "Close links") {
        application.endBackgroundTask(task)
        task = .invalid
      }
      DispatchQueue.main.asyncAfter(deadline: .now() + 5) {
        if task != .invalid { application.endBackgroundTask(task) }
        task = .invalid
      }
      self?.changed("background")
    }
    center.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { [weak self] _ in
      self?.changed("foreground")
    }
  }

  // MARK: Background and foreground

  /// Changes the app's Rust has not taken yet, and its waiting ask.
  private var lifecycle: [String] = []
  private var lifecycleWaiter: Invoke?

  private func changed(_ phase: String) {
    if let waiter = lifecycleWaiter {
      lifecycleWaiter = nil
      waiter.resolve(["phase": phase])
    } else {
      lifecycle.append(phase)
    }
  }

  /// The app's next move to the background or back ("background" or
  /// "foreground"): answered when it happens. Not a page's tab hiding, a
  /// sheet or the Face ID prompt.
  @objc public func nextLifecycle(_ invoke: Invoke) {
    DispatchQueue.main.async {
      if self.lifecycle.isEmpty {
        self.lifecycleWaiter?.reject("Asked again.")
        self.lifecycleWaiter = invoke
      } else {
        invoke.resolve(["phase": self.lifecycle.removeFirst()])
      }
    }
  }

  // MARK: Push

  /// Asks to show notifications, then for this phone's APNs token, and
  /// registers it with the relay: the relay's send capability for it.
  @objc public func registerPush(_ invoke: Invoke) {
    struct Args: Decodable { let relayUrl: String }
    guard let args = try? invoke.parseArgs(Args.self), let relay = URL(string: args.relayUrl) else {
      invoke.reject("No relay address.")
      return
    }
    UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { allowed, error in
      guard allowed else {
        invoke.reject(error?.localizedDescription ?? "Notifications are not allowed for Maris. Allow them in Settings.")
        return
      }
      MarisNativePlugin.pushToken { token, problem in
        guard let token = token else {
          invoke.reject(problem ?? "This phone has no push token.")
          return
        }
        MarisNativePlugin.register(token: token, at: relay) { capability, problem in
          if let capability = capability {
            invoke.resolve(["sendCapability": capability])
          } else {
            invoke.reject(problem ?? "The relay did not answer.")
          }
        }
      }
    }
  }

  /// The folder the app shares with its notification extension.
  @objc public func sharedFolder(_ invoke: Invoke) {
    guard let folder = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: sharedGroup) else {
      invoke.reject("This build has no shared folder for its notifications.")
      return
    }
    invoke.resolve(["path": folder.path])
  }

  /// The notification the user tapped since the app last asked, if any.
  @objc public func takeTapped(_ invoke: Invoke) {
    DispatchQueue.main.async {
      let taken = self.tapped
      self.tapped = nil
      if let taken = taken {
        invoke.resolve(["hostRef": taken["hostRef"] ?? "", "itemId": taken["itemId"] ?? ""])
      } else {
        invoke.resolve(["hostRef": "", "itemId": ""])
      }
    }
  }

  /// How long to wait for APNs: it holds the request while it cannot reach
  /// Apple, and would otherwise never answer.
  private static let tokenWait: TimeInterval = 30
  private static var tokenRound = 0

  private static func pushToken(_ answer: @escaping (String?, String?) -> Void) {
    DispatchQueue.main.async {
      tokenWaiters.append(answer)
      tokenRound += 1
      let round = tokenRound
      UIApplication.shared.registerForRemoteNotifications()
      DispatchQueue.main.asyncAfter(deadline: .now() + tokenWait) {
        guard round == tokenRound, !tokenWaiters.isEmpty else { return }
        tokenArrived(nil, "Apple's push service did not answer. Check that this phone is online, then try again.")
      }
    }
  }

  fileprivate static func tokenArrived(_ token: String?, _ problem: String?) {
    DispatchQueue.main.async {
      let waiting = tokenWaiters
      tokenWaiters = []
      waiting.forEach { $0(token, problem) }
    }
  }

  /// UIKit tells the app delegate about the token; Tauri's delegate does not
  /// listen, so the two answers are added to its class.
  private static var hooked = false
  private static func installTokenHooks() {
    guard !hooked, let delegate = UIApplication.shared.delegate else { return }
    hooked = true
    let owner: AnyClass = type(of: delegate)
    let registered: @convention(block) (AnyObject, UIApplication, Data) -> Void = { _, _, token in
      tokenArrived(token.map { String(format: "%02x", $0) }.joined(), nil)
    }
    let failed: @convention(block) (AnyObject, UIApplication, NSError) -> Void = { _, _, error in
      tokenArrived(nil, "No push token: \(error.localizedDescription)")
    }
    class_addMethod(
      owner, #selector(UIApplicationDelegate.application(_:didRegisterForRemoteNotificationsWithDeviceToken:)),
      imp_implementationWithBlock(registered), "v@:@@")
    class_addMethod(
      owner, #selector(UIApplicationDelegate.application(_:didFailToRegisterForRemoteNotificationsWithError:)),
      imp_implementationWithBlock(failed), "v@:@@")
  }

  private static func register(token: String, at relay: URL, answer: @escaping (String?, String?) -> Void) {
    var request = URLRequest(url: relay.appendingPathComponent("v1/register"))
    request.httpMethod = "POST"
    request.setValue("application/json", forHTTPHeaderField: "content-type")
    request.timeoutInterval = 20
    #if DEBUG
      let sandbox = true
    #else
      let sandbox = false
    #endif
    request.httpBody = try? JSONSerialization.data(withJSONObject: ["platform": "apns", "token": token, "sandbox": sandbox])
    URLSession.shared.dataTask(with: request) { data, response, error in
      if let error = error {
        answer(nil, "The relay could not be reached: \(error.localizedDescription)")
        return
      }
      let status = (response as? HTTPURLResponse)?.statusCode ?? 0
      guard status == 200, let data = data,
        let body = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
        let capability = body["sendCapability"] as? String
      else {
        answer(nil, "The relay refused this phone (\(status)).")
        return
      }
      answer(capability, nil)
    }.resume()
  }

  // MARK: Keychain

  /// The phone's secrets, as generic passwords on this device only: never in
  /// a backup or iCloud, readable once the phone was first unlocked after a
  /// restart (a notice can arrive while it is locked). `shared` puts an item
  /// in the App Group's access group, which the notification extension reads.
  private static func secretQuery(_ name: String, shared: Bool) -> [String: Any] {
    var query: [String: Any] = [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: keychainService,
      kSecAttrAccount as String: name,
    ]
    if shared { query[kSecAttrAccessGroup as String] = sharedGroup }
    return query
  }

  private struct SecretArgs: Decodable {
    let name: String
    let shared: Bool
    let value: String?
  }

  @objc public func readSecret(_ invoke: Invoke) {
    guard let args = try? invoke.parseArgs(SecretArgs.self) else { return invoke.reject("No secret named.") }
    var query = MarisNativePlugin.secretQuery(args.name, shared: args.shared)
    query[kSecReturnData as String] = true
    query[kSecMatchLimit as String] = kSecMatchLimitOne
    var item: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &item)
    switch status {
    case errSecSuccess:
      invoke.resolve(["found": true, "value": (item as? Data)?.base64EncodedString() ?? ""])
    case errSecItemNotFound:
      invoke.resolve(["found": false, "value": ""])
    default:
      invoke.reject("The Keychain could not be read (\(status)).")
    }
  }

  @objc public func writeSecret(_ invoke: Invoke) {
    guard let args = try? invoke.parseArgs(SecretArgs.self), let value = args.value.flatMap({ Data(base64Encoded: $0) })
    else { return invoke.reject("No secret to keep.") }
    let query = MarisNativePlugin.secretQuery(args.name, shared: args.shared)
    let attributes: [String: Any] = [
      kSecValueData as String: value,
      kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
    ]
    var status = SecItemUpdate(query as CFDictionary, attributes as CFDictionary)
    if status == errSecItemNotFound {
      status = SecItemAdd(query.merging(attributes) { $1 } as CFDictionary, nil)
    }
    status == errSecSuccess ? invoke.resolve() : invoke.reject("The Keychain could not keep it (\(status)).")
  }

  @objc public func deleteSecret(_ invoke: Invoke) {
    guard let args = try? invoke.parseArgs(SecretArgs.self) else { return invoke.reject("No secret named.") }
    let status = SecItemDelete(MarisNativePlugin.secretQuery(args.name, shared: args.shared) as CFDictionary)
    status == errSecSuccess || status == errSecItemNotFound
      ? invoke.resolve() : invoke.reject("The Keychain could not remove it (\(status)).")
  }

  // MARK: The Companion key and the user's presence

  /// The user's presence for the open app session: asked once, used again
  /// for each computer the session opens with, ended when the app locks.
  private static var sessionPresence: LAContext?
  /// One prompt at a time, off the main thread.
  private static let presenceQueue = DispatchQueue(label: "dev.localfirst.maris.presence")

  /// The user's presence, on `presenceQueue`: the session's if it is open
  /// and `fresh` is false, else a new prompt. An error is for the user.
  private static func presence(fresh: Bool, reason: String) -> Result<LAContext, Refusal> {
    if !fresh, let context = sessionPresence { return .success(context) }
    let context = LAContext()
    context.localizedReason = reason
    var answer: Result<LAContext, Refusal> = .failure(Refusal("Cancelled.", declined: true))
    let done = DispatchSemaphore(value: 0)
    context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason) { allowed, error in
      answer = allowed ? .success(context) : .failure(Refusal(presenceProblem(error), declined: true))
      done.signal()
    }
    done.wait()
    if case .success(let context) = answer, !fresh { sessionPresence = context }
    return answer
  }

  private static func presenceProblem(_ error: Error?) -> String {
    switch (error as? LAError)?.code {
    case .userCancel?, .appCancel?, .systemCancel?: return "Cancelled."
    case .passcodeNotSet?: return "Set a passcode on this iPhone: Maris keeps its key behind it."
    case .biometryLockout?: return "Face ID is locked. Unlock the iPhone with its passcode, then try again."
    default: return error?.localizedDescription ?? "This iPhone could not tell that it is you."
    }
  }

  /// Whether this phone can ask for its owner at all: Face ID, Touch ID or a
  /// passcode.
  private static var canAskPresence: Bool {
    LAContext().canEvaluatePolicy(.deviceOwnerAuthentication, error: nil)
  }

  private static func enclaveKey(context: LAContext?) -> SecKey? {
    var query: [String: Any] = [
      kSecClass as String: kSecClassKey,
      kSecAttrApplicationTag as String: enclaveTag,
      kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
      kSecAttrTokenID as String: kSecAttrTokenIDSecureEnclave,
      kSecReturnRef as String: true,
    ]
    if let context = context { query[kSecUseAuthenticationContext as String] = context }
    var item: CFTypeRef?
    guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess, let item = item else { return nil }
    return (item as! SecKey)
  }

  /// The Companion key in the Secure Enclave, made the first time: P-256,
  /// never leaving this phone, usable only after Face ID, Touch ID or the
  /// passcode, and only while a passcode is set. Answers its public key
  /// (X9.63), or `enclave: false` where there is no Secure Enclave (the
  /// simulator).
  @objc public func companionKey(_ invoke: Invoke) {
    MarisNativePlugin.presenceQueue.async {
      // The iOS 27 simulator says it has a Secure Enclave, but makes no key in it.
      #if targetEnvironment(simulator)
        let enclave = false
      #else
        let enclave = SecureEnclave.isAvailable
      #endif
      guard enclave else { return invoke.resolve(["enclave": false, "publicKey": ""]) }
      var key = MarisNativePlugin.enclaveKey(context: nil)
      if key == nil {
        guard MarisNativePlugin.canAskPresence else {
          return invoke.reject("Set a passcode on this iPhone: Maris keeps its key behind it.")
        }
        var error: Unmanaged<CFError>?
        guard
          let access = SecAccessControlCreateWithFlags(
            nil, kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly, [.privateKeyUsage, .userPresence], &error)
        else { return invoke.reject("The key's access could not be set.") }
        let attributes: [String: Any] = [
          kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
          kSecAttrKeySizeInBits as String: 256,
          kSecAttrTokenID as String: kSecAttrTokenIDSecureEnclave,
          kSecPrivateKeyAttrs as String: [
            kSecAttrIsPermanent as String: true,
            kSecAttrApplicationTag as String: enclaveTag,
            kSecAttrAccessControl as String: access,
          ],
        ]
        key = SecKeyCreateRandomKey(attributes as CFDictionary, &error)
        guard key != nil else {
          let problem = error?.takeRetainedValue().localizedDescription ?? "no reason given"
          return invoke.reject("The Secure Enclave made no key: \(problem)")
        }
      }
      guard let made = key, let publicKey = SecKeyCopyPublicKey(made),
        let bytes = SecKeyCopyExternalRepresentation(publicKey, nil) as Data?
      else { return invoke.reject("The Companion key's public half could not be read.") }
      invoke.resolve(["enclave": true, "publicKey": bytes.base64EncodedString()])
    }
  }

  private struct SignArgs: Decodable {
    let message: String
    let fresh: Bool
    let reason: String
  }

  /// Signs with the Secure Enclave key (ECDSA, SHA-256, DER) after the
  /// user's presence: asked now if `fresh`, else once per app session.
  @objc public func companionSign(_ invoke: Invoke) {
    guard let args = try? invoke.parseArgs(SignArgs.self), let message = Data(base64Encoded: args.message) else {
      return invoke.reject("Nothing to sign.")
    }
    MarisNativePlugin.presenceQueue.async {
      switch MarisNativePlugin.sign(message, fresh: args.fresh, reason: args.reason, again: true) {
      case .success(let signature): invoke.resolve(["signature": signature.base64EncodedString(), "declined": ""])
      case .failure(let problem) where problem.declined: invoke.resolve(["signature": "", "declined": problem.message])
      case .failure(let problem): invoke.reject(problem.message)
      }
    }
  }

  /// On `presenceQueue`.
  private static func sign(_ message: Data, fresh: Bool, reason: String, again: Bool) -> Result<Data, Refusal> {
    let context: LAContext
    switch presence(fresh: fresh, reason: reason) {
    case .success(let asked): context = asked
    case .failure(let problem): return .failure(problem)
    }
    guard let key = enclaveKey(context: context) else {
      return .failure(Refusal("This phone's Companion key is gone. Pair with your computers again."))
    }
    var error: Unmanaged<CFError>?
    if let signature = SecKeyCreateSignature(key, .ecdsaSignatureMessageX962SHA256, message as CFData, &error) as Data? {
      return .success(signature)
    }
    // The session's presence may have lapsed: ask once more.
    if !fresh, again {
      sessionPresence = nil
      return sign(message, fresh: fresh, reason: reason, again: false)
    }
    return .failure(Refusal(error?.takeRetainedValue().localizedDescription ?? "The Companion key did not sign."))
  }

  /// Where there is no Secure Enclave (the simulator), a software key stands
  /// in; this asks for the user's presence before it signs, as the hardware
  /// key would, when the phone can ask (a simulator with Face ID enrolled).
  /// Answers whether it asked.
  @objc public func confirmPresence(_ invoke: Invoke) {
    guard let args = try? invoke.parseArgs(SignArgs.self) else { return invoke.reject("No reason given.") }
    MarisNativePlugin.presenceQueue.async {
      guard MarisNativePlugin.canAskPresence else { return invoke.resolve(["asked": false, "declined": ""]) }
      switch MarisNativePlugin.presence(fresh: args.fresh, reason: args.reason) {
      case .success: invoke.resolve(["asked": true, "declined": ""])
      case .failure(let problem): invoke.resolve(["asked": true, "declined": problem.message])
      }
    }
  }

  /// The app session ended (the app locked): the next one asks again.
  @objc public func endPresence(_ invoke: Invoke) {
    MarisNativePlugin.presenceQueue.async {
      MarisNativePlugin.sessionPresence?.invalidate()
      MarisNativePlugin.sessionPresence = nil
      invoke.resolve()
    }
  }

  /// Reads one QR code: with the camera, or, where there is none (the
  /// simulator), from a photo the user picks.
  @objc public func scanCode(_ invoke: Invoke) {
    DispatchQueue.main.async {
      guard self.scanning == nil, let presenter = self.manager.viewController else {
        invoke.reject("A scan is already open.")
        return
      }
      self.scanning = invoke
      if AVCaptureDevice.default(for: .video) != nil {
        self.presentCamera(on: presenter)
      } else {
        self.presentPhotoPicker(on: presenter)
      }
    }
  }

  fileprivate func finish(text: String?, error: String? = nil) {
    DispatchQueue.main.async {
      guard let invoke = self.scanning else { return }
      self.scanning = nil
      let done = {
        if let text = text {
          invoke.resolve(["text": text])
        } else {
          invoke.reject(error ?? "Cancelled.")
        }
      }
      if let scanner = self.scanner {
        self.scanner = nil
        scanner.dismiss(animated: true, completion: done)
      } else {
        done()
      }
    }
  }

  private func presentCamera(on presenter: UIViewController) {
    let controller = CameraScanner()
    controller.onResult = { [weak self] text, error in self?.finish(text: text, error: error) }
    controller.modalPresentationStyle = .fullScreen
    scanner = controller
    presenter.present(controller, animated: true)
  }

  private func presentPhotoPicker(on presenter: UIViewController) {
    var configuration = PHPickerConfiguration()
    configuration.filter = .images
    configuration.selectionLimit = 1
    let picker = PHPickerViewController(configuration: configuration)
    picker.delegate = self
    scanner = picker
    presenter.present(picker, animated: true)
  }
}

extension MarisNativePlugin: PHPickerViewControllerDelegate {
  func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
    guard let provider = results.first?.itemProvider else {
      finish(text: nil)
      return
    }
    // The picture's own bytes: some library pictures will not load as a
    // UIImage object, every one has a data representation.
    provider.loadDataRepresentation(forTypeIdentifier: UTType.image.identifier) { [weak self] data, error in
      guard let data = data, let picture = CIImage(data: data) else {
        self?.finish(text: nil, error: "That picture could not be opened\(error.map { ": \($0.localizedDescription)" } ?? ".")")
        return
      }
      guard let text = readCode(in: picture) else {
        self?.finish(text: nil, error: "No pairing code was found in that picture.")
        return
      }
      self?.finish(text: text)
    }
  }
}

/// The first QR code in a picture.
func readCode(in picture: CIImage) -> String? {
  guard let detector = CIDetector(ofType: CIDetectorTypeQRCode, context: nil, options: [CIDetectorAccuracy: CIDetectorAccuracyHigh])
  else { return nil }
  return detector.features(in: picture).compactMap { ($0 as? CIQRCodeFeature)?.messageString }.first
}

/// A full-screen camera that reads the first QR code it sees.
final class CameraScanner: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
  var onResult: ((String?, String?) -> Void)?
  private let session = AVCaptureSession()
  private var answered = false

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .black
    guard let device = AVCaptureDevice.default(for: .video),
      let input = try? AVCaptureDeviceInput(device: device),
      session.canAddInput(input)
    else {
      answer(nil, "The camera could not be used. Allow it in Settings, or paste the ticket.")
      return
    }
    session.addInput(input)
    let output = AVCaptureMetadataOutput()
    guard session.canAddOutput(output) else {
      answer(nil, "The camera cannot read codes.")
      return
    }
    session.addOutput(output)
    output.setMetadataObjectsDelegate(self, queue: .main)
    output.metadataObjectTypes = [.qr]

    let preview = AVCaptureVideoPreviewLayer(session: session)
    preview.videoGravity = .resizeAspectFill
    preview.frame = view.bounds
    view.layer.addSublayer(preview)

    let cancel = UIButton(type: .system)
    cancel.setTitle("Cancel", for: .normal)
    cancel.setTitleColor(.white, for: .normal)
    cancel.titleLabel?.font = .preferredFont(forTextStyle: .headline)
    cancel.addTarget(self, action: #selector(cancelled), for: .touchUpInside)
    cancel.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(cancel)
    NSLayoutConstraint.activate([
      cancel.centerXAnchor.constraint(equalTo: view.centerXAnchor),
      cancel.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -24),
    ])
    DispatchQueue.global(qos: .userInitiated).async { self.session.startRunning() }
  }

  override func viewDidLayoutSubviews() {
    super.viewDidLayoutSubviews()
    view.layer.sublayers?.compactMap { $0 as? AVCaptureVideoPreviewLayer }.forEach { $0.frame = view.bounds }
  }

  @objc private func cancelled() {
    answer(nil, nil)
  }

  func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject], from connection: AVCaptureConnection) {
    guard let code = objects.compactMap({ ($0 as? AVMetadataMachineReadableCodeObject)?.stringValue }).first else { return }
    answer(code, nil)
  }

  private func answer(_ text: String?, _ error: String?) {
    guard !answered else { return }
    answered = true
    session.stopRunning()
    onResult?(text, error)
  }
}

extension MarisNativePlugin: UNUserNotificationCenterDelegate {
  /// Shown while the app is open too: the app reads again on its own.
  func userNotificationCenter(
    _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
    withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
  ) {
    completionHandler([.banner, .list, .sound])
  }

  func userNotificationCenter(
    _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
    withCompletionHandler completionHandler: @escaping () -> Void
  ) {
    let info = response.notification.request.content.userInfo
    if let hostRef = info["hostRef"] as? String, let itemId = info["itemId"] as? String {
      DispatchQueue.main.async {
        // The app takes it: now if it is in front, else when it comes there.
        self.tapped = ["hostRef": hostRef, "itemId": itemId]
        self.trigger("tapped", data: [:])
      }
    }
    completionHandler()
  }
}

@_cdecl("init_plugin_maris_native")
func initPlugin() -> Plugin {
  return MarisNativePlugin()
}
