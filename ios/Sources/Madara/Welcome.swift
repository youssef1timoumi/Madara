import SwiftUI
import VisionKit

/// How to link the computer.
struct Welcome: View {
    @EnvironmentObject private var model: Model
    @State private var scans = false

    var body: some View {
        VStack(spacing: 0) {
            Spacer()
            Eyes(awake: true, size: 2.6)
                .padding(.horizontal, 34).padding(.vertical, 26)
                .background(Color(white: 0.09), in: .capsule)
            Text("Madara").font(.system(size: 34, weight: .bold, design: .rounded)).padding(.top, 26)
            Text("Share screenshots, photos and files\nbetween this iPhone and your computer.")
                .multilineTextAlignment(.center).foregroundStyle(.secondary).padding(.top, 6)
            VStack(alignment: .leading, spacing: 18) {
                step(1, "Open Madara on your computer and go to its iPhone page.")
                step(2, "Press \"Show code\".")
                step(3, "Scan it, here or with the Camera app.")
            }
            .padding(22)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color(white: 0.09), in: .rect(cornerRadius: 26))
            .padding(.top, 34)
            Spacer()
            Button { scans = true } label: {
                Text("Scan the code").font(.headline).foregroundStyle(.black).frame(maxWidth: .infinity).frame(height: 54)
                    .background(.white, in: .capsule)
            }
        }
        .padding(22)
        .sheet(isPresented: $scans) { Scan() }
    }

    private func step(_ n: Int, _ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 14) {
            Text("\(n)").font(.subheadline.bold()).foregroundStyle(.secondary).frame(width: 14)
            Text(text).font(.subheadline)
        }
    }
}

struct Scan: View {
    @EnvironmentObject private var model: Model
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Group {
            if DataScannerViewController.isSupported {
                Scanner { text in
                    dismiss()
                    model.scanned(text)
                }
                .ignoresSafeArea()
            } else {
                Text("Scan the code with the Camera app instead.").padding(40).multilineTextAlignment(.center)
            }
        }
        .overlay(alignment: .bottom) {
            Text("Point at the code on your computer").font(.subheadline.weight(.semibold))
                .padding(.horizontal, 18).padding(.vertical, 11).background(.ultraThinMaterial, in: .capsule).padding(30)
        }
    }
}

private struct Scanner: UIViewControllerRepresentable {
    let found: (String) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(found) }

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let scanner = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])], qualityLevel: .balanced, isHighlightingEnabled: true)
        scanner.delegate = context.coordinator
        return scanner
    }

    func updateUIViewController(_ scanner: DataScannerViewController, context: Context) {
        // The first time it asks for the camera.
        if !scanner.isScanning { try? scanner.startScanning() }
    }

    static func dismantleUIViewController(_ scanner: DataScannerViewController, coordinator: Coordinator) { scanner.stopScanning() }

    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        private var found: ((String) -> Void)?
        init(_ found: @escaping (String) -> Void) { self.found = found }

        func dataScanner(_ scanner: DataScannerViewController, didAdd added: [RecognizedItem], allItems: [RecognizedItem]) {
            for case .barcode(let code) in added {
                guard let text = code.payloadStringValue, let found else { continue }
                self.found = nil
                UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                found(text)
                return
            }
        }
    }
}
