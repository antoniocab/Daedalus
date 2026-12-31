import AppKit

// Disposable target. No global input, app activation or user data.
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 320, height: 140),
                      styleMask: [.titled], backing: .buffered, defer: false)
window.title = "Reloj · Ensayo de Daedalus"
let label = NSTextField(labelWithString: "01:05")
label.font = .monospacedDigitSystemFont(ofSize: 44, weight: .medium)
label.sizeToFit()
label.setFrameOrigin(NSPoint(x: (320 - label.frame.width)/2, y: (140 - label.frame.height)/2))
window.contentView?.addSubview(label)
window.center()
window.orderFrontRegardless()
print(window.windowNumber)
fflush(stdout)
DispatchQueue.main.asyncAfter(deadline: .now() + 4) { app.terminate(nil) }
app.run()
