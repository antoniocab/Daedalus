import SwiftUI
import AppKit
import Darwin
import Foundation

let profile = CommandLine.arguments.dropFirst().firstIndex(of: "--profile").flatMap {
    CommandLine.arguments.dropFirst($0 + 1).first
}.map { URL(fileURLWithPath: $0) } ?? FileManager.default.homeDirectoryForCurrentUser
    .appendingPathComponent("Library/Application Support/Daedalus/ipc")
let session = Session()
if CommandLine.arguments.contains("--probe-providers") {
    let rows = try Installation.scan(versions:CommandLine.arguments.contains("--versions"))
    guard rows.count==5,Installation.status(installed:"2.9.9",latest:"2.10.0")=="Estable más reciente",
        Installation.status(installed:"0.1.0-alpha",latest:"0.2.0")=="Canal distinto" else {exit(1)}
    for row in rows {print(row.name,row.origin,row.version ?? "—")}
} else if CommandLine.arguments.contains("--probe-session") {
    guard CommandLine.arguments.contains("--profile") else {exit(2)}
    do {
        let first = try session.open(profile:profile)
        guard session.controls else {throw Failure("La prueba requiere un perfil nuevo.")}
        let repo = profile.appendingPathComponent("temporary-project")
        try FileManager.default.createDirectory(at:repo,withIntermediateDirectories:false)
        try session.select(repo)
        guard let id = session.project else {exit(1)}
        let grant = try session.call(["op":"request_permission","project":id,"permission":"apply"])
        guard grant["active"] is Frame else {exit(1)}
        _ = try session.call(["op":"background","enabled":true])
        try session.startTest()
        _ = try session.resume()
        let cursor = session.lastSeq
        session.close()
        _ = try session.open(profile:profile)
        let recovered = try session.call(["op":"session_status"])
        guard first.hasPrefix(session.title), session.controls, cursor > 0,
              recovered["active"] is NSNull, recovered["background"] as? Bool == true,
              try session.call(["op":"background","enabled":false])["background"] as? Bool == false
              else {exit(1)}
        for _ in 0..<50 {
            if let state = try session.resume(), state.contains("completed"), session.lastSeq > cursor {
                print("OK · mismo PID, control y cursor recuperados sin heredar permisos")
                session.close()
                exit(0)
            }
            Thread.sleep(forTimeInterval:0.03)
        }
        exit(1)
    } catch {print(error.localizedDescription);exit(1)}
} else if CommandLine.arguments.contains("--probe") {
    do { print(try session.open(profile: profile)) }
    catch { FileHandle.standardError.write(Data(error.localizedDescription.utf8)); exit(1) }
} else {
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 930, height: 690),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
    window.title = "Daedalus · Diagnóstico local"
    let monitor = Monitor()
    window.contentView = NSHostingView(rootView: Diagnostics(monitor:monitor))
    window.setContentSize(NSSize(width:930,height:690))
    window.center()
    window.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps: true)
    _ = NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification,
        object: window, queue: .main) { _ in NSApplication.shared.terminate(nil) }
    monitor.start()
    app.run()
}
