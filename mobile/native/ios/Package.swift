// swift-tools-version:5.9

import PackageDescription

let package = Package(
  name: "tauri-plugin-maris-native",
  platforms: [.iOS(.v15)],
  products: [
    .library(name: "tauri-plugin-maris-native", type: .static, targets: ["tauri-plugin-maris-native"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "tauri-plugin-maris-native",
      dependencies: [.byName(name: "Tauri")],
      path: "Sources")
  ]
)
