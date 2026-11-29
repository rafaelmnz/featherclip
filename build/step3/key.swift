import CoreGraphics
import Foundation
let code = UInt16(CommandLine.arguments[1])!
let hold = Double(CommandLine.arguments[2])!
let cmd = CommandLine.arguments.count > 3
let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true)!
let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false)!
if cmd { down.flags = .maskCommand; up.flags = .maskCommand }
down.post(tap: .cghidEventTap); Thread.sleep(forTimeInterval: hold); up.post(tap: .cghidEventTap)
