// Who spoke (D-094): FluidAudio's offline diarizer (pyannote community-1 segmentation, its voice
// prints, PLDA + VBx clustering) on the Neural Engine, for `kernel/ai/speakers.rs`.
//
//   newdawn-voices diarize <models> <audio>   → {"voices":[{"turns","print"}]}
//   newdawn-voices prints <models> <audio>    stdin {"spans":[[ms,ms]…]} → {"prints":[[…]…]}, one
//                                             per span ([] for a span outside the audio)
//   newdawn-voices live <models>              → {"ready":true}; then per request on stdin (a u32 LE
//                                             sample count, that many f32 LE at 16 kHz) one line:
//                                             {"print":[…]} or {"error":"…"}; ends at end of input
//
// Models come from <models> (bundled with the app); nothing is ever downloaded: FluidAudio's own
// downloader is switched off and never called. Errors: {"error":"…"} and exit code 1.
import CoreML
import FluidAudio
import Foundation

func emit(_ object: [String: Any]) {
    let data = (try? JSONSerialization.data(withJSONObject: object)) ?? Data("{}".utf8)
    FileHandle.standardOutput.write(data + Data("\n".utf8))
}

func fail(_ message: String) -> Never {
    emit(["error": message])
    exit(1)
}

/// Unit length, so the app compares prints by cosine.
func unit(_ v: [Float]) -> [Float] {
    let norm = sqrt(v.reduce(0) { $0 + $1 * $1 })
    return norm > 0 ? v.map { $0 / norm } : v
}

/// The four Core ML models and the PLDA parameters, loaded the way FluidAudio's own loader does
/// (FBank on the CPU, the rest anywhere) — but from the app's folder, with no cache or download.
func loadModels(_ folder: URL) throws -> OfflineDiarizerModels {
    let started = Date()
    func model(_ name: String, _ units: MLComputeUnits) throws -> MLModel {
        let config = MLModelConfiguration()
        config.computeUnits = units
        config.allowLowPrecisionAccumulationOnGPU = true
        return try MLModel(contentsOf: folder.appendingPathComponent(name), configuration: config)
    }
    let json = try Data(contentsOf: folder.appendingPathComponent("plda-parameters.json"))
    guard
        let root = try JSONSerialization.jsonObject(with: json) as? [String: Any],
        let tensors = root["tensors"] as? [String: Any],
        let psi = tensors["psi"] as? [String: Any],
        let base64 = psi["data_base64"] as? String,
        let bytes = Data(base64Encoded: base64, options: .ignoreUnknownCharacters),
        bytes.count >= MemoryLayout<Float>.size
    else { throw NSError(domain: "newdawn-voices", code: 1, userInfo: [NSLocalizedDescriptionKey: "bad plda-parameters.json"]) }
    let floats = bytes.withUnsafeBytes { Array($0.bindMemory(to: Float.self)) }
    return OfflineDiarizerModels(
        segmentationModel: try model("Segmentation.mlmodelc", .all),
        fbankModel: try model("FBank.mlmodelc", .cpuOnly),
        embeddingModel: try model("Embedding.mlmodelc", .all),
        pldaRhoModel: try model("PldaRho.mlmodelc", .all),
        pldaPsi: floats.map { Double($0) },
        compilationDuration: Date().timeIntervalSince(started)
    )
}

/// `speakers`: how many people spoke, when the owner says so ("Find again" with a count).
func diarizer(_ folder: String, speakers: Int? = nil) -> OfflineDiarizerManager {
    var config = OfflineDiarizerConfig()
    config.clustering.numSpeakers = speakers
    let manager = OfflineDiarizerManager(config: config)
    do {
        manager.initialize(models: try loadModels(URL(fileURLWithPath: folder)))
    } catch {
        fail("loading the voice models: \(error.localizedDescription)")
    }
    return manager
}

func samples(_ path: String) -> [Float] {
    do {
        return try AudioConverter().resampleAudioFile(path: path)
    } catch {
        fail("reading the recording: \(error.localizedDescription)")
    }
}

let ms = { (seconds: Double) in Int((seconds * 1000).rounded()) }

ModelHub.offlineMode = true
AppLogger.minimumLevel = .error
let args = CommandLine.arguments
guard args.count >= 3 else { fail("usage: newdawn-voices diarize|prints|live <models> [audio] [speakers]") }

switch args[1] {
case "diarize" where args.count == 4 || args.count == 5:
    let manager = diarizer(args[2], speakers: args.count == 5 ? Int(args[4]) : nil)
    let audio = samples(args[3])
    do {
        let result = try await manager.process(audio: audio)
        var turns: [String: [[Int]]] = [:]
        var order: [String] = []
        for s in result.segments where s.endTimeSeconds > s.startTimeSeconds {
            if turns[s.speakerId] == nil { order.append(s.speakerId) }
            turns[s.speakerId, default: []].append([ms(Double(s.startTimeSeconds)), ms(Double(s.endTimeSeconds))])
        }
        let prints = result.speakerDatabase ?? [:]
        emit(["voices": order.compactMap { id -> [String: Any]? in
            guard let print = prints[id] else { return nil }
            return ["turns": turns[id] ?? [], "print": unit(print)]
        }])
    } catch OfflineDiarizationError.noSpeechDetected {
        emit(["voices": [Any]()])  // silence: no voice, not a failure
    } catch {
        fail("finding who spoke: \(error.localizedDescription)")
    }

case "prints" where args.count == 4:
    let manager = diarizer(args[2])
    let audio = samples(args[3])
    guard
        let request = try? JSONSerialization.jsonObject(with: FileHandle.standardInput.readDataToEndOfFile()) as? [String: Any],
        let spans = request["spans"] as? [[Int]]
    else { fail("expected {\"spans\":[[start_ms,end_ms]…]}") }
    let length = Double(audio.count) / 16_000
    let ranges = spans.map { span -> Range<TimeInterval>? in
        guard span.count == 2 else { return nil }
        let (start, end) = (Double(span[0]) / 1000, min(Double(span[1]) / 1000, length))
        return start < end ? start..<end : nil
    }
    do {
        var prints = try await manager.embedSpans(
            audioSource: ArrayAudioSampleSource(samples: audio), spans: ranges.compactMap { $0 }
        ).makeIterator()
        // In step with the request: an empty print for a span that wasn't there.
        emit(["prints": ranges.map { $0 == nil ? [] : unit(prints.next() ?? []) }])
    } catch {
        fail("printing the voice: \(error.localizedDescription)")
    }

case "live" where args.count == 3:
    let manager = diarizer(args[2])
    emit(["ready": true])
    let input = FileHandle.standardInput
    while true {
        let head = input.readData(ofLength: 4)
        guard head.count == 4 else { break }
        let count = Int(head.withUnsafeBytes { UInt32(littleEndian: $0.loadUnaligned(as: UInt32.self)) })
        let body = input.readData(ofLength: count * 4)
        guard body.count == count * 4 else { break }
        guard count >= 1_600 else {
            emit(["error": "at least 0.1 s of audio"])
            continue
        }
        let audio = body.withUnsafeBytes { Array($0.bindMemory(to: Float.self)) }
        do {
            let print = try await manager.embedSpans(
                audioSource: ArrayAudioSampleSource(samples: audio),
                spans: [0..<Double(audio.count) / 16_000]
            )
            emit(["print": unit(print.first ?? [])])
        } catch {
            emit(["error": error.localizedDescription])
        }
    }

default:
    fail("usage: newdawn-voices diarize|prints|live <models> [audio]")
}
