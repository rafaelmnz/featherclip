import CoreGraphics
import Foundation
// ⌘V held like remote input: key-downs every 30 ms without the autorepeat flag.
let duration = Double(CommandLine.arguments[1])!
func key(_ down: Bool) { let e = CGEvent(keyboardEventSource: nil, virtualKey: 9, keyDown: down)!; e.flags = .maskCommand; e.post(tap: .cghidEventTap) }
let start = Date(); key(true)
while Date().timeIntervalSince(start) < duration { Thread.sleep(forTimeInterval: 0.03); key(true) }
key(false)
