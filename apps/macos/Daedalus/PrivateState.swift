import Foundation
import Darwin

// Only auxiliary preferences use this fallback. Never reset a clock or the database.
enum PrivateState {
    static func read<T: Decodable>(_ url: URL, fallback: T) throws -> T {
        let fd = open(url.path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
        guard fd >= 0 else {
            if errno == ENOENT { return fallback }
            throw Failure("No se pudo abrir la configuración local de forma segura.")
        }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        defer { try? file.close() }
        var attrs = stat()
        guard fstat(fd, &attrs) == 0, attrs.st_mode & S_IFMT == S_IFREG,
              attrs.st_uid == geteuid(), attrs.st_nlink == 1, fchmod(fd, 0o600) == 0
        else { throw Failure("Configuración local no privada.") }
        if attrs.st_size <= 4_194_304 {
            let bytes = try file.read(upToCount: 4_194_305) ?? Data()
            if let value = try? JSONDecoder().decode(T.self, from: bytes) { return value }
        }
        let backup = url.appendingPathExtension("corrupt-" + UUID().uuidString)
        try FileManager.default.moveItem(at: url, to: backup)
        NotificationCenter.default.post(name: recovered, object: backup.lastPathComponent)
        return fallback
    }
    static let recovered = Notification.Name("DaedalusRecoveredPreferences")

    static func save<T: Encodable>(_ value: T, to url: URL) throws {
        let data = try JSONEncoder().encode(value)
        guard data.count <= 4_194_304 else { throw Failure("Configuración demasiado grande.") }
        let temp = url.appendingPathExtension(UUID().uuidString)
        let fd = open(temp.path, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0o600)
        guard fd >= 0 else { throw Failure("No se pudo crear la configuración privada.") }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        defer { try? file.close(); unlink(temp.path) }
        try file.write(contentsOf: data)
        try file.synchronize()
        guard rename(temp.path, url.path) == 0 else { throw Failure("No se pudo actualizar la configuración.") }
    }
}
