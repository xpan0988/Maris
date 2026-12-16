import AVFoundation
import CoreImage
import PhotosUI
import UniformTypeIdentifiers
import Tauri
import UIKit
import UserNotifications
import WebKit

/// The App Group the app and its notification extension share: the
/// extension reads the notification keys there.
let sharedGroup = "group.dev.localfirst.maris.companion"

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
