import AppKit
import UniformTypeIdentifiers

// Built only from a project selected in AppKit and a single-use Legion grant.
struct DesktopTarget {
    let root: URL
    let path: String
    let device: UInt64
    let inode: UInt64
    let reveal: Bool

    // A picker can stay open for minutes. Recheck the target just before handing it to macOS.
    func verifiedURL() throws -> URL {
        let changed = Failure("El destino ha cambiado. Actualiza el explorador.")
        let parts = path.split(separator:"/", omittingEmptySubsequences:false)
        var url = root
        var info = stat()
        for part in parts {
            guard !part.isEmpty, part != ".", part != ".." else { throw changed }
            url.appendPathComponent(String(part), isDirectory:false)
            guard lstat(url.path, &info) == 0, info.st_mode & S_IFMT != S_IFLNK else { throw changed }
        }
        let kind = info.st_mode & S_IFMT
        guard url.resolvingSymlinksInPath().path == url.path,
              UInt64(truncatingIfNeeded:info.st_dev) == device, info.st_ino == inode,
              (kind == S_IFREG && info.st_nlink == 1 && (reveal || info.st_mode & 0o111 == 0))
                || (kind == S_IFDIR && reveal) else { throw changed }
        return url
    }

    private func chooseApplication() -> URL? {
        let panel = NSOpenPanel()
        panel.directoryURL = URL(fileURLWithPath:"/Applications")
        panel.allowedContentTypes = [.applicationBundle]
        panel.message = "Elige una aplicación para abrir " + (path as NSString).lastPathComponent
        panel.prompt = "Abrir"
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        return panel.runModal() == .OK ? panel.url : nil
    }

    func dispatch(choose: Bool, smoke: Bool, reply: @escaping (Any?, String?) -> Void) {
        do {
            let url = try verifiedURL()
            if smoke {
                print("OK · destino autorizado ·", reveal ? "reveal" : (choose ? "choose" : "open"), path)
                reply([:], nil)
                return
            }
            let workspace = NSWorkspace.shared
            if reveal {
                workspace.activateFileViewerSelecting([url])
                reply([:], nil)
                return
            }
            let preferred = choose ? nil : workspace.urlForApplication(toOpen:url)
            guard let application = preferred ?? chooseApplication() else {
                reply(["cancelled":true], nil)
                return
            }
            let config = NSWorkspace.OpenConfiguration()
            workspace.open([try verifiedURL()], withApplicationAt:application, configuration:config) { _, error in
                DispatchQueue.main.async {
                    if let error { reply(nil,error.localizedDescription) }
                    else { reply([:],nil) }
                }
            }
        } catch { reply(nil,error.localizedDescription) }
    }
}
