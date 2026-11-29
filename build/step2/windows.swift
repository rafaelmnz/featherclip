import CoreGraphics
import Foundation
// Prints "<window number> <owner> <x> <y> <w> <h>" for on-screen windows of processes whose name contains the argument.
let needle = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "featherclip"
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
for w in list {
    let owner = w[kCGWindowOwnerName as String] as? String ?? ""
    guard owner.lowercased().contains(needle.lowercased()) else { continue }
    let n = w[kCGWindowNumber as String] as? Int ?? 0
    let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
    print(n, owner.replacingOccurrences(of: " ", with: "_"), b["X"] ?? 0, b["Y"] ?? 0, b["Width"] ?? 0, b["Height"] ?? 0)
}
