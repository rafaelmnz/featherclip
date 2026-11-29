import CoreGraphics
import Foundation
// mouse.swift x0 y0 x1 y1: press at (x0,y0), drag to (x1,y1) in steps, release.
let a = CommandLine.arguments.dropFirst().compactMap { Double($0) }
let start = CGPoint(x: a[0], y: a[1]), end = CGPoint(x: a[2], y: a[3])
func post(_ type: CGEventType, _ p: CGPoint) { CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: p, mouseButton: .left)!.post(tap: .cghidEventTap) }
post(.mouseMoved, start); Thread.sleep(forTimeInterval: 0.2)
post(.leftMouseDown, start); Thread.sleep(forTimeInterval: 0.2)
for i in 1...40 { let t = Double(i) / 40; post(.leftMouseDragged, CGPoint(x: start.x + (end.x - start.x) * t, y: start.y + (end.y - start.y) * t)); Thread.sleep(forTimeInterval: 0.02) }
Thread.sleep(forTimeInterval: 0.4); post(.leftMouseUp, end)
