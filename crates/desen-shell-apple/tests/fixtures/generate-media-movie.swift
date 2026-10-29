// Root-only native BGRA passthrough remux + actual native sample verification.
// Reads the ORIGINAL RGB samples; no encoder, pixel fabrication or codec swap.
import Foundation
import AVFoundation
import CoreMedia
import CoreVideo
import Dispatch

func require(_ value: @autoclosure () -> Bool, _ text: String) throws {
    if !value() { throw NSError(domain: "DesenFixtureVerification", code: 1, userInfo: [NSLocalizedDescriptionKey: text]) }
}
func checked(_ code: OSStatus, _ op: String) throws {
    if code != noErr { throw NSError(domain: NSOSStatusErrorDomain, code: Int(code), userInfo: [NSLocalizedDescriptionKey: op]) }
}
func errors(_ error: NSError, _ depth: Int = 0) {
    print("native BGRA error depth=\(depth) domain=\(error.domain) code=\(error.code) userInfo=\(error.userInfo)")
    if depth < 8, let underlying = error.userInfo[NSUnderlyingErrorKey] as? NSError { errors(underlying, depth + 1) }
}
func u32(_ bytes: [UInt8], _ offset: Int) -> Int {
    bytes[offset..<offset+4].reduce(0) { ($0 << 8) | Int($1) }
}
func originalSamples(_ url: URL) throws -> [[UInt8]] {
    let bytes = [UInt8](try Data(contentsOf: url))
    var at = 0
    var samples: [[UInt8]] = []
    while at + 8 <= bytes.count {
        let length = u32(bytes, at)
        try require(length >= 8 && at + length <= bytes.count, "invalid original atom extent")
        let kind = String(bytes: bytes[at+4..<at+8], encoding: .ascii)
        if kind == "mdat" {
            try require(length == 248, "original five48-byte raw24 samples required")
            for i in 0..<5 { samples.append(Array(bytes[at+8+i*48..<at+8+(i+1)*48])) }
        }
        at += length
    }
    try require(at == bytes.count && samples.count == 5, "exact original mdat required")
    let colors: [[UInt8]] = [[255,0,0],[0,255,0],[0,0,255],[255,255,255],[0,0,0]]
    for i in 0..<5 {
        try require(samples[i] == Array(repeating: colors[i], count: 16).flatMap { $0 }, "source authored RGB frame changed")
    }
    return samples
}
func bgraBytes(_ rgb: [UInt8]) -> [UInt8] {
    stride(from: 0, to: rgb.count, by: 3).flatMap { [rgb[$0+2], rgb[$0+1], rgb[$0], 255] }
}
func remux(_ samples: [[UInt8]], _ url: URL) throws {
    var nativeSamples: [CMSampleBuffer] = []
    var nativeFormats: [CMVideoFormatDescription] = []
    for (i, rgb) in samples.enumerated() {
        let bytes = bgraBytes(rgb)
        var image: CVPixelBuffer?
        try checked(CVPixelBufferCreate(kCFAllocatorDefault, 4, 4, kCVPixelFormatType_32BGRA, nil, &image), "allocate actual lossless BGRA fixture frame")
        guard let image else { throw NSError(domain: "DesenFixtureVerification", code: 20) }
        try checked(CVPixelBufferLockBaseAddress(image, []), "lock BGRA fixture")
        guard let base = CVPixelBufferGetBaseAddress(image) else { CVPixelBufferUnlockBaseAddress(image, []); throw NSError(domain: "DesenFixtureVerification", code: 21) }
        let row = CVPixelBufferGetBytesPerRow(image)
        if row < 16 { CVPixelBufferUnlockBaseAddress(image, []); throw NSError(domain: "DesenFixtureVerification", code: 24, userInfo: [NSLocalizedDescriptionKey: "BGRA native row shorter than authored4pixel row"]) }
        bytes.withUnsafeBytes { source in
            for y in 0..<4 { base.advanced(by: y*row).copyMemory(from: source.baseAddress!.advanced(by: y*16), byteCount: 16) }
        }
        CVPixelBufferUnlockBaseAddress(image, [])
        var format: CMVideoFormatDescription?
        try checked(CMVideoFormatDescriptionCreateForImageBuffer(allocator: kCFAllocatorDefault, imageBuffer: image, formatDescriptionOut: &format), "derive actual native BGRA format")
        guard let format else { throw NSError(domain: "DesenFixtureVerification", code: 22) }
        try require(CMFormatDescriptionGetMediaSubType(format) == kCVPixelFormatType_32BGRA, "actual fixture format is not BGRA")
        var timing = CMSampleTimingInfo(duration: CMTime(value: 100, timescale: 1000), presentationTimeStamp: CMTime(value: Int64(i*100), timescale: 1000), decodeTimeStamp: .invalid)
        var sample: CMSampleBuffer?
        try checked(CMSampleBufferCreateReadyWithImageBuffer(allocator: kCFAllocatorDefault, imageBuffer: image, formatDescription: format, sampleTiming: &timing, sampleBufferOut: &sample), "make actual BGRA fixture sample")
        guard let sample else { throw NSError(domain: "DesenFixtureVerification", code: 23) }
        nativeSamples.append(sample); nativeFormats.append(format)
    }
    try require(nativeSamples.count == 5 && nativeFormats.count == 5, "five original frame owners required")
    let writer = try AVAssetWriter(outputURL: url, fileType: .mov)
    let input = AVAssetWriterInput(mediaType: .video, outputSettings: nil, sourceFormatHint: nativeFormats[0])
    input.expectsMediaDataInRealTime = false
    try require(writer.canAdd(input), "native writer cannot accept BGRA passthrough")
    writer.add(input)
    try require(writer.startWriting(), "native writer start failed: \(String(describing: writer.error))")
    writer.startSession(atSourceTime: .zero)
    for sample in nativeSamples {
        let start = Date()
        while !input.isReadyForMoreMediaData && writer.status == .writing && Date().timeIntervalSince(start) < 15 { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01)) }
        try require(input.isReadyForMoreMediaData && writer.status == .writing, "native BGRA input never ready: \(String(describing: writer.error))")
        try require(input.append(sample), "actual BGRA append failed: \(String(describing: writer.error))")
        print("native BGRA append count=\(CMSampleBufferGetNumSamples(sample)) pts_ms=\(CMTimeGetSeconds(CMSampleBufferGetPresentationTimeStamp(sample))*1000)")
    }
    input.markAsFinished()
    writer.endSession(atSourceTime: CMTime(value: 500, timescale: 1000))
    let done = DispatchSemaphore(value: 0)
    writer.finishWriting { done.signal() }
    let start = Date()
    while done.wait(timeout: .now()) != .success && Date().timeIntervalSince(start) < 15 { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01)) }
    try require(writer.status == .completed, "native BGRA finish failed: \(String(describing: writer.error))")
    print("native BGRA writer completed, status=\(writer.status.rawValue)")
}
func imageBytes(_ image: CVPixelBuffer, _ format: OSType, _ channels: Int) throws -> [UInt8] {
    try require(CVPixelBufferGetPixelFormatType(image) == format && CVPixelBufferGetWidth(image) == 4 && CVPixelBufferGetHeight(image) == 4, "actual native image format/dimensions differ")
    try checked(CVPixelBufferLockBaseAddress(image, .readOnly), "lock native sample")
    defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
    guard let base = CVPixelBufferGetBaseAddress(image) else { throw NSError(domain: "DesenFixtureVerification", code: 5) }
    let row = CVPixelBufferGetBytesPerRow(image)
    try require(row >= 4*channels, "native row shorter than authored pixels")
    var result: [UInt8] = []
    for y in 0..<4 { result += Array(UnsafeBufferPointer(start: base.advanced(by: y*row).assumingMemoryBound(to: UInt8.self), count: 4*channels)) }
    return result
}
func verify(_ url: URL, _ samples: [[UInt8]], _ bgra: Bool) throws {
    let asset = AVURLAsset(url: url)
    guard let track = asset.tracks(withMediaType: .video).first else { throw NSError(domain: "DesenFixtureVerification", code: 6) }
    let descriptions = track.formatDescriptions as! [CMFormatDescription]
    try require(descriptions.count == 1 && CMFormatDescriptionGetMediaSubType(descriptions[0]) == kCVPixelFormatType_32BGRA, "native writer changed BGRA subtype")
    let reader = try AVAssetReader(asset: asset)
    let output = AVAssetReaderTrackOutput(track: track, outputSettings: bgra ? [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA] : nil)
    try require(reader.canAdd(output), "native BGRA reader cannot add output")
    reader.add(output)
    try require(reader.startReading(), "native BGRA reader start failed")
    var index = 0
    var calls = 0
    while let sample = output.copyNextSampleBuffer() {
        calls += 1
        let number = CMSampleBufferGetNumSamples(sample)
        if number == 0 { print("native BGRA verification marker-only bgra=\(bgra)"); continue }
        try require(index < 5 && number == 1, "wrong native sample count")
        let ms = CMTimeGetSeconds(CMSampleBufferGetPresentationTimeStamp(sample))*1000
        try require(ms == Double(index*100), "native sample timestamp changed")
        let actual: [UInt8]
        let expected = bgraBytes(samples[index])
        if let image = CMSampleBufferGetImageBuffer(sample) {
            actual = try imageBytes(image, kCVPixelFormatType_32BGRA, 4)
        } else if !bgra, let block = CMSampleBufferGetDataBuffer(sample) {
            try require(CMBlockBufferGetDataLength(block) == 64, "BGRA sample byte length changed")
            var copied = [UInt8](repeating: 0, count: 64)
            try copied.withUnsafeMutableBytes { raw in try checked(CMBlockBufferCopyDataBytes(block, atOffset: 0, dataLength: 64, destination: raw.baseAddress!), "read native BGRA sample") }
            actual = copied
        } else { throw NSError(domain: "DesenFixtureVerification", code: 8) }
        try require(actual == expected, "actual native BGRA sample pixels changed")
        print("native BGRA verified bgra=\(bgra) index=\(index) time_ms=\(ms) actual_bytes=\(actual.count)")
        index += 1
    }
    if let error = reader.error { errors(error as NSError) }
    try require(index == 5 && reader.status == .completed, "native BGRA verification incomplete: count=\(index), status=\(reader.status.rawValue)")
}
do {
    try require(CommandLine.arguments.count == 3, "usage: INPUT_CANONICAL_RAW24.mov NEW_OUTPUT.mov")
    let input = URL(fileURLWithPath: CommandLine.arguments[1])
    let output = URL(fileURLWithPath: CommandLine.arguments[2])
    try require(!FileManager.default.fileExists(atPath: output.path), "new immutable output required")
    let samples = try originalSamples(input)
    try remux(samples, output)
    try verify(output, samples, false)
    try verify(output, samples, true)
    print("native_bgra_fixture: actual lossless passthrough and five original RGB+alpha samples verified")
} catch { errors(error as NSError); exit(1) }
