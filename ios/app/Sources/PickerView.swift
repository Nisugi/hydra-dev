import AVFoundation
import SwiftUI

/// The list of connections: the computers running Hydra heard on the home
/// network, and those saved. One heard for the first time is paired by
/// scanning the code its hub shows beside the web page's address; from then
/// on a tap opens it. Each saved connection shows whether its page answers.
struct PickerView: View {
    @ObservedObject var model: Model
    @ObservedObject var browser: HydraBrowser
    /// Saved connection's id → whether its page answered.
    @State private var live: [String: Bool] = [:]
    @State private var scanning = false
    /// The heard connection a scan is pairing with; `nil` for any.
    @State private var scanningFor: HydraBrowser.Heard?
    @State private var adding = false
    @State private var trouble: String?
    @AppStorage(keepScreenOnKey) private var keepScreenOn = true

    static let accent = Color(red: 0xD7 / 255.0, green: 0xAD / 255.0, blue: 0x63 / 255.0)

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                // The lists scroll on their own, so the buttons below are
                // always on screen.
                List {
                    Section("On this phone") {
                        Button {
                            model.playHere()
                        } label: {
                            HStack(spacing: 10) {
                                Image(systemName: "iphone")
                                    .foregroundColor(Self.accent)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text("Play on this phone")
                                        .foregroundColor(.primary)
                                    Text("Log a character in here, no computer needed")
                                        .font(.caption)
                                        .foregroundColor(.secondary)
                                }
                            }
                        }
                        Toggle(isOn: $keepScreenOn) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Keep the screen on")
                                Text("While a character's page shows. With the screen off, iOS drops the phone's game connections.")
                                    .font(.caption)
                                    .foregroundColor(.secondary)
                            }
                        }
                        .tint(Self.accent)
                    }
                    Section("On this network") {
                        if let trouble = browser.trouble {
                            Text(trouble)
                                .foregroundColor(.secondary)
                                .font(.callout)
                        } else if browser.heard.isEmpty {
                            Text("Looking for computers running Hydra… One is heard while its web page is served (the hub's Web page setting).")
                                .foregroundColor(.secondary)
                                .font(.callout)
                        }
                        ForEach(browser.heard) { heard in
                            Button {
                                tapped(heard)
                            } label: {
                                heardRow(heard)
                            }
                        }
                    }
                    Section("Saved") {
                        if model.saved.isEmpty {
                            Text("None yet: tap a computer above, or scan its hub's code.")
                                .foregroundColor(.secondary)
                                .font(.callout)
                        }
                        ForEach(model.saved) { hydra in
                            Button {
                                model.open(hydra)
                            } label: {
                                savedRow(hydra)
                            }
                        }
                        .onDelete { offsets in
                            let ids = offsets.map { model.saved[$0].id }
                            for id in ids {
                                model.forget(id: id)
                            }
                        }
                    }
                }

                VStack(spacing: 10) {
                    Button {
                        scanningFor = nil
                        scanning = true
                    } label: {
                        Label("Scan a hub's code", systemImage: "qrcode.viewfinder")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                    Button {
                        adding = true
                    } label: {
                        Label("Add by address", systemImage: "keyboard")
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                }
                .padding(.horizontal, 16)
                .padding(.bottom, 10)
            }
            .navigationTitle("Connections")
            .toolbar { EditButton() }
        }
        .tint(Self.accent)
        .sheet(isPresented: $adding) {
            AddByAddressView { hydra in
                adding = false
                model.pair(hydra)
            }
        }
        .sheet(isPresented: $scanning) {
            QRScannerView { text in
                scanning = false
                scanned(text)
            }
            .ignoresSafeArea()
        }
        .alert(
            trouble ?? "",
            isPresented: Binding(get: { trouble != nil }, set: { if !$0 { trouble = nil } })
        ) {
            Button("OK", role: .cancel) {}
        }
        .onAppear { browser.start() }
        .onDisappear { browser.stop() }
        .task(id: model.saved.map(\.id)) {
            await lookAtSaved()
        }
    }

    // MARK: - Rows

    @ViewBuilder
    private func heardRow(_ heard: HydraBrowser.Heard) -> some View {
        HStack(spacing: 10) {
            Image(systemName: "dot.radiowaves.left.and.right")
                .foregroundColor(Self.accent)
            VStack(alignment: .leading, spacing: 2) {
                Text(heard.name)
                    .foregroundColor(.primary)
                Text(heard.host.map { "\($0):\(heard.port ?? HydraStore.defaultPort)" } ?? "finding its address…")
                    .font(.system(.caption, design: .monospaced))
                    .foregroundColor(.secondary)
            }
            Spacer()
            Text(savedAs(heard) == nil ? "pair" : "paired")
                .font(.caption2)
                .foregroundColor(.secondary)
        }
    }

    @ViewBuilder
    private func savedRow(_ hydra: HydraStore.Saved) -> some View {
        HStack(spacing: 10) {
            Circle()
                .fill(live[hydra.id] == true ? Color.green : Color(white: 0.4))
                .frame(width: 9, height: 9)
            VStack(alignment: .leading, spacing: 2) {
                Text(hydra.name)
                    .foregroundColor(.primary)
                Text("\(hydra.host):\(hydra.port)")
                    .font(.system(.caption, design: .monospaced))
                    .foregroundColor(.secondary)
            }
            Spacer()
            Text(live[hydra.id].map { $0 ? "answering" : "not answering" } ?? "…")
                .font(.caption2)
                .foregroundColor(.secondary)
        }
    }

    // MARK: - Pairing

    /// The saved Hydra `heard` is, by the name it announces.
    private func savedAs(_ heard: HydraBrowser.Heard) -> HydraStore.Saved? {
        model.saved.first { $0.name == heard.name }
    }

    /// A heard Hydra tapped: opened when paired, at the address it is heard
    /// at now; otherwise paired first, by its code.
    private func tapped(_ heard: HydraBrowser.Heard) {
        if var saved = savedAs(heard) {
            if let host = heard.host {
                saved.host = host
                saved.port = heard.port ?? saved.port
            }
            model.pair(saved)
            return
        }
        scanningFor = heard
        scanning = true
    }

    /// A code scanned: the page's address the hub shows,
    /// `http://<address>:<port>/#pairing=<code>`.
    private func scanned(_ text: String) {
        guard let code = Self.read(text) else {
            trouble = "That is not a hub's code: scan the one the hub shows beside its web page's address."
            return
        }
        // Named as the connection being paired, if the code is its; else
        // as the computer heard at its address; else by its address.
        let named: String
        if let pairing = scanningFor, pairing.host == nil || pairing.host == code.host {
            named = pairing.name
        } else if let heard = browser.heard.first(where: { $0.host == code.host && $0.port == code.port }) {
            named = heard.name
        } else {
            named = "Hydra at \(code.host)"
        }
        scanningFor = nil
        model.pair(HydraStore.Saved(name: named, host: code.host, port: code.port, pairing: code.pairing))
    }

    /// The address and pairing in a hub's code; `nil` for anything else.
    static func read(_ text: String) -> (host: String, port: Int, pairing: String)? {
        guard let parts = URLComponents(string: text.trimmingCharacters(in: .whitespacesAndNewlines)),
              ["http", "https"].contains(parts.scheme ?? ""),
              let host = parts.host, !host.isEmpty,
              let fragment = parts.fragment
        else { return nil }
        let said = fragment.split(separator: "&").compactMap { pair -> (String, String)? in
            let kv = pair.split(separator: "=", maxSplits: 1)
            return kv.count == 2 ? (String(kv[0]), String(kv[1])) : nil
        }
        guard let pairing = said.first(where: { $0.0 == "pairing" })?.1, !pairing.isEmpty else { return nil }
        return (host, parts.port ?? 80, pairing)
    }

    // MARK: - Whether the saved answer

    /// Ask each saved connection's page at once, briefly.
    private func lookAtSaved() async {
        await withTaskGroup(of: (String, Bool).self) { group in
            for hydra in model.saved {
                group.addTask { (hydra.id, await Self.answers(hydra)) }
            }
            for await (id, answers) in group {
                live[id] = answers
            }
        }
    }

    /// Whether `hydra`'s page answers: one of its small files asked for,
    /// with two seconds to come.
    private static func answers(_ hydra: HydraStore.Saved) async -> Bool {
        let at = hydra.host.contains(":") && !hydra.host.hasPrefix("[") ? "[\(hydra.host)]" : hydra.host
        guard let url = URL(string: "http://\(at):\(hydra.port)/manifest.webmanifest") else { return false }
        var request = URLRequest(url: url)
        request.timeoutInterval = 2
        guard let (_, response) = try? await URLSession.shared.data(for: request) else { return false }
        return (response as? HTTPURLResponse)?.statusCode == 200
    }
}

/// A connection added by its address and pairing code, as the hub shows
/// them.
private struct AddByAddressView: View {
    let onSave: (HydraStore.Saved) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var host = ""
    @State private var port = String(HydraStore.defaultPort)
    @State private var pairing = ""

    private var trimmedHost: String { host.trimmingCharacters(in: .whitespaces) }
    private var trimmedPairing: String { pairing.trimmingCharacters(in: .whitespaces) }
    private var portNumber: UInt16? { UInt16(port.trimmingCharacters(in: .whitespaces)) }

    var body: some View {
        NavigationStack {
            Form {
                Section("Connection") {
                    TextField("Name (optional)", text: $name)
                        .autocorrectionDisabled()
                }
                Section("Where") {
                    TextField("Address (e.g. 192.168.1.21)", text: $host)
                        .autocorrectionDisabled()
                        .textInputAutocapitalization(.never)
                        .keyboardType(.URL)
                    TextField("Port", text: $port)
                        .keyboardType(.numberPad)
                }
                Section {
                    TextField("Pairing code", text: $pairing)
                        .autocorrectionDisabled()
                        .textInputAutocapitalization(.never)
                } footer: {
                    Text("The hub's web page address ends with #pairing= and the code.")
                }
            }
            .navigationTitle("Add a connection")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        guard let number = portNumber, number > 0, !trimmedHost.isEmpty, !trimmedPairing.isEmpty
                        else { return }
                        let named = name.trimmingCharacters(in: .whitespaces)
                        onSave(HydraStore.Saved(
                            name: named.isEmpty ? "Hydra at \(trimmedHost)" : named,
                            host: trimmedHost,
                            port: Int(number),
                            pairing: trimmedPairing
                        ))
                    }
                    .disabled(trimmedHost.isEmpty || trimmedPairing.isEmpty || (portNumber ?? 0) == 0)
                }
            }
        }
        .preferredColorScheme(.dark)
    }
}

/// The camera, reading the first QR code it sees.
private struct QRScannerView: UIViewControllerRepresentable {
    let onScan: (String) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(onScan: onScan) }

    func makeUIViewController(context: Context) -> ScannerController {
        let controller = ScannerController()
        controller.onScan = { context.coordinator.handle($0) }
        return controller
    }

    func updateUIViewController(_ controller: ScannerController, context: Context) {}

    final class Coordinator {
        let onScan: (String) -> Void
        private var fired = false

        init(onScan: @escaping (String) -> Void) { self.onScan = onScan }

        /// The first code read, only.
        func handle(_ text: String) {
            guard !fired else { return }
            fired = true
            onScan(text)
        }
    }
}

/// A capture session that says each QR code it reads.
final class ScannerController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    var onScan: ((String) -> Void)?
    private let session = AVCaptureSession()
    private var preview: AVCaptureVideoPreviewLayer?

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        configure()
    }

    private func configure() {
        guard let device = AVCaptureDevice.default(for: .video),
              let input = try? AVCaptureDeviceInput(device: device),
              session.canAddInput(input)
        else { return }
        session.addInput(input)

        let output = AVCaptureMetadataOutput()
        guard session.canAddOutput(output) else { return }
        session.addOutput(output)
        output.setMetadataObjectsDelegate(self, queue: .main)
        output.metadataObjectTypes = [.qr]

        let layer = AVCaptureVideoPreviewLayer(session: session)
        layer.videoGravity = .resizeAspectFill
        layer.frame = view.layer.bounds
        view.layer.addSublayer(layer)
        preview = layer

        // Started off the main thread, which it would stall.
        DispatchQueue.global(qos: .userInitiated).async { [session] in
            session.startRunning()
        }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        preview?.frame = view.layer.bounds
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        if session.isRunning {
            DispatchQueue.global(qos: .userInitiated).async { [session] in
                session.stopRunning()
            }
        }
    }

    func metadataOutput(
        _ output: AVCaptureMetadataOutput,
        didOutput objects: [AVMetadataObject],
        from connection: AVCaptureConnection
    ) {
        guard let code = objects.first as? AVMetadataMachineReadableCodeObject,
              let text = code.stringValue
        else { return }
        onScan?(text)
    }
}
