// A0 spike: on-device Apple Speech (SFSpeechRecognizer) over a directory of WAV files.
// Prints the same JSON lines as whisper-bench, so ../score.py scores both.
//
// Never asks for permission unless --request-auth is given: at night (no user at the Mac)
// run only `apple-stt --status`. Build: see ../README.md.
import Foundation
import Speech

let args = CommandLine.arguments
func statusName(_ s: SFSpeechRecognizerAuthorizationStatus) -> String {
    switch s {
    case .notDetermined: return "notDetermined"
    case .denied: return "denied"
    case .restricted: return "restricted"
    case .authorized: return "authorized"
    @unknown default: return "unknown"
    }
}

let locale = Locale(identifier: "ru-RU")
guard let recognizer = SFSpeechRecognizer(locale: locale) else {
    FileHandle.standardError.write("ru-RU recognizer unavailable\n".data(using: .utf8)!)
    exit(3)
}
var status = SFSpeechRecognizer.authorizationStatus()
if args.contains("--status") {
    print("{\"auth\":\"\(statusName(status))\",\"available\":\(recognizer.isAvailable),\"on_device\":\(recognizer.supportsOnDeviceRecognition)}")
    exit(0)
}
if status != .authorized {
    guard args.contains("--request-auth") else {
        FileHandle.standardError.write("speech recognition not authorized (\(statusName(status))); rerun with --request-auth while at the Mac\n".data(using: .utf8)!)
        exit(2)
    }
    let sem = DispatchSemaphore(value: 0)
    SFSpeechRecognizer.requestAuthorization { s in status = s; sem.signal() }
    sem.wait()
    guard status == .authorized else { exit(2) }
}
guard args.count >= 2, let dir = args.last, !dir.hasPrefix("--") else {
    FileHandle.standardError.write("usage: apple-stt [--status] [--request-auth] <wav-dir>\n".data(using: .utf8)!)
    exit(64)
}

let files = (try FileManager.default.contentsOfDirectory(atPath: dir))
    .filter { $0.hasSuffix(".wav") }.sorted()
for name in files {
    let url = URL(fileURLWithPath: dir).appendingPathComponent(name)
    let req = SFSpeechURLRecognitionRequest(url: url)
    req.requiresOnDeviceRecognition = true  // never send audio to Apple servers
    req.shouldReportPartialResults = true
    req.addsPunctuation = true
    let start = Date()
    var firstMs: Int? = nil
    var text = ""
    var done = false
    let task = recognizer.recognitionTask(with: req) { result, error in
        if let r = result {
            if firstMs == nil { firstMs = Int(Date().timeIntervalSince(start) * 1000) }
            text = r.bestTranscription.formattedString
            if r.isFinal { done = true }
        }
        if error != nil { done = true }
    }
    while !done { RunLoop.current.run(until: Date().addingTimeInterval(0.01)) }
    _ = task
    let totalMs = Int(Date().timeIntervalSince(start) * 1000)
    let audioMs = (try? AVAudioFile(forReading: url)).map { Int(Double($0.length) / $0.fileFormat.sampleRate * 1000) } ?? 1
    let obj: [String: Any] = ["file": name, "text": text, "audio_ms": audioMs,
                              "first_ms": firstMs ?? totalMs, "total_ms": totalMs, "load_ms": 0]
    let data = try JSONSerialization.data(withJSONObject: obj)
    print(String(data: data, encoding: .utf8)!)
}
