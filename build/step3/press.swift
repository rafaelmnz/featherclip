import CoreGraphics
import Foundation
let hold = Double(CommandLine.arguments[1])!
let down = CGEvent(keyboardEventSource: nil, virtualKey: 9, keyDown: true)!; down.flags = .maskCommand
let up = CGEvent(keyboardEventSource: nil, virtualKey: 9, keyDown: false)!; up.flags = .maskCommand
down.post(tap: .cghidEventTap); Thread.sleep(forTimeInterval: hold); up.post(tap: .cghidEventTap)
