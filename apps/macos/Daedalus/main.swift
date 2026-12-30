import AppKit
import WebKit

final class Desktop: NSObject, NSApplicationDelegate, WKScriptMessageHandlerWithReply, WKNavigationDelegate, NSWindowDelegate {
    private let queue = DispatchQueue(label: "Daedalus.Legion")
    private var bridge: Bridge!
    private var window: NSWindow!
    private var web: WKWebView!
    private let smoke = CommandLine.arguments.contains("--smoke")
    private var fixture: URL?
    private var index: URL!
    private var quitting = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        let home = FileManager.default.homeDirectoryForCurrentUser
        var profile = home.appendingPathComponent("Library/Application Support/Daedalus/desktop")
        if smoke {
            let tmp = URL(fileURLWithPath: "/tmp/dd-" + UUID().uuidString)
            do {
                try FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: false,
                                                        attributes: [.posixPermissions: 0o700])
                fixture = tmp
                profile = tmp.appendingPathComponent("profile")
            } catch { fail(error.localizedDescription) }
        }
        bridge = Bridge(profile)
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "desktop")
        web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = self
        web.setValue(false, forKey: "drawsBackground")
        let rect = NSRect(x:0,y:0,width:1160,height:760)
        window = NSWindow(contentRect:rect,styleMask:[.titled,.closable,.resizable,.miniaturizable,.fullSizeContentView],backing:.buffered,defer:false)
        NSApp.applicationIconImage = NSImage(contentsOf: Bundle.main.url(forResource:"mark",withExtension:"png",subdirectory:"ui")!)
        window.title = "Daedalus"
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width:840,height:550)
        window.delegate = self
        window.appearance = NSAppearance(named:.darkAqua)
        let panel = NSVisualEffectView(frame:rect)
        panel.material = .sidebar
        panel.blendingMode = .behindWindow
        window.contentView = panel
        web.frame = panel.bounds
        web.autoresizingMask = [.width,.height]
        panel.addSubview(web)
        window.center()
        if !smoke { window.setFrameAutosaveName("Daedalus.M3") }
        let menu = NSMenu()
        func group(_ name: String) -> NSMenu {
            let item = NSMenuItem()
            menu.addItem(item)
            let sub = NSMenu(title:name)
            item.submenu = sub
            return sub
        }
        group("Daedalus").addItem(withTitle:"Salir de Daedalus",action:#selector(NSApplication.terminate(_:)),keyEquivalent:"q")
        let file = group("Archivo")
        file.addItem(withTitle:"Abrir carpeta…",action:#selector(openFolder),keyEquivalent:"o").target = self
        file.addItem(withTitle:"Cerrar ventana",action:#selector(NSWindow.performClose(_:)),keyEquivalent:"w")
        let edit = group("Edición")
        for (name,cmd,key) in [("Deshacer","undo:","z"),("Cortar","cut:","x"),("Copiar","copy:","c"),("Pegar","paste:","v"),("Seleccionar todo","selectAll:","a")] {
            edit.addItem(withTitle:name,action:NSSelectorFromString(cmd),keyEquivalent:key)
        }
        NSApp.mainMenu = menu
        index = Bundle.main.url(forResource:"index",withExtension:"html",subdirectory:"ui")!
        web.loadFileURL(index,allowingReadAccessTo:index.deletingLastPathComponent())
        window.makeKeyAndOrderFront(nil)
        if !smoke { NSApp.activate(ignoringOtherApps:true) }
    }

    @objc func openFolder() { web.evaluateJavaScript("document.getElementById('open')?.click()") }
    func webView(_ view: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        decisionHandler(action.request.url == index && action.targetFrame?.isMainFrame == true ? .allow : .cancel)
    }
    func webView(_ view: WKWebView, didFinish navigation: WKNavigation!) {
        if smoke {
            let url = Bundle.main.url(forResource:"smoke",withExtension:"js")!
            web.evaluateJavaScript(try! String(contentsOf:url,encoding:.utf8)) { _, error in
                if let error { self.fail(error.localizedDescription) }
            }
        }
    }
    private func fail(_ message: String) -> Never {
        fputs(message + "\n",stderr)
        if let fixture { try? FileManager.default.removeItem(at: fixture) }
        exit(1)
    }
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage,
                               replyHandler reply: @escaping (Any?, String?) -> Void) {
        guard message.frameInfo.isMainFrame, web.url == index, let input = message.body as? Frame,
              let op = input["op"] as? String else { reply(nil,"Origen no válido"); return }
        var selected: URL?
        if op == "open" {
            if let fixture {
                let name = input["test"] as? String == "B" ? "B" : "A"
                let dir = fixture.appendingPathComponent(name)
                try? FileManager.default.createDirectory(at:dir,withIntermediateDirectories:true)
                try? name.write(to:dir.appendingPathComponent("README.md"),atomically:true,encoding:.utf8)
                if !FileManager.default.fileExists(atPath:dir.appendingPathComponent(".git").path) {
                    let git = Process()
                    git.executableURL = URL(fileURLWithPath:"/usr/bin/git")
                    git.arguments = ["init","-q","-b","main",dir.path]
                    git.environment = ["HOME":fixture.path,"GIT_CONFIG_NOSYSTEM":"1"]
                    do { try git.run(); git.waitUntilExit() } catch { fail(error.localizedDescription) }
                    if git.terminationStatus != 0 { fail("git init") }
                }
                selected = dir
            } else {
                let panel = NSOpenPanel()
                panel.canChooseDirectories = true
                panel.canChooseFiles = false
                panel.prompt = "Abrir proyecto"
                guard panel.runModal() == .OK, let url = panel.url else { reply([:],nil); return }
                selected = url
            }
        } else if op == "drag" {
            if let event = NSApp.currentEvent, event.type == .leftMouseDown { window.performDrag(with:event) }
            reply([:],nil); return
        } else if op == "finish" && smoke {
            if let error = input["error"] as? String { fail(error) }
            reply([:],nil)
            print("OK · interfaz, dos proyectos, borrador, historial y aislamiento")
            NSApp.terminate(nil)
            return
        } else if let args = input["operation"] as? Frame, args["action"] as? String == "send_provider" {
            guard !smoke, let target = args["target"] as? Frame,
                  let provider = target["provider"] as? String, let model = target["model"] as? String,
                  let text = args["text"] as? String else { reply(nil,"Proveedor desactivado"); return }
            let alert = NSAlert()
            alert.messageText = "Enviar a " + provider + " · " + model
            alert.informativeText = "Se enviará este mensaje sin historial ni archivos adjuntos. Puede consumir cuota.\n\n" + text
            alert.addButton(withTitle:"Cancelar")
            alert.addButton(withTitle:"Enviar")
            guard alert.runModal() == .alertSecondButtonReturn else {reply(["cancelled":true],nil);return}
        }
        let folder = selected
        queue.async {
            do {
                let result = try folder.map { try self.bridge.select($0) } ?? self.bridge.perform(input)
                DispatchQueue.main.async { reply(result,nil) }
            } catch {
                DispatchQueue.main.async { reply(nil,error.localizedDescription) }
            }
        }
    }
    func windowShouldClose(_ sender:NSWindow) -> Bool { NSApp.terminate(nil); return false }
    func applicationShouldTerminate(_ sender:NSApplication) -> NSApplication.TerminateReply {
        if smoke { return .terminateNow }
        if quitting { return .terminateLater }
        quitting = true
        web.callAsyncJavaScript("return await window.flushDrafts()", arguments:[:], in:nil, in:.page) { result in
            self.quitting = false
            if case .failure(let error) = result {
                let alert = NSAlert()
                alert.messageText = "Hay borradores sin guardar"
                alert.informativeText = error.localizedDescription
                alert.addButton(withTitle:"Volver")
                alert.addButton(withTitle:"Salir sin guardar")
                sender.reply(toApplicationShouldTerminate:alert.runModal() == .alertSecondButtonReturn)
            } else { sender.reply(toApplicationShouldTerminate:true) }
        }
        return .terminateLater
    }
    func applicationWillTerminate(_ notification:Notification) {
        if let fixture { try? FileManager.default.removeItem(at: fixture) }
    }
}
let app = NSApplication.shared
let desktop = Desktop()
app.setActivationPolicy(.regular)
app.delegate = desktop
app.run()
