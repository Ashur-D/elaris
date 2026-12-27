// SPDX-License-Identifier: GPL-3.0-only

import AppKit
import SwiftUI

private let panels = ["Elements", "Console", "Sources", "Network"]

#if compiler(>=6.4)
@available(macOS 27, *)
private struct PanelSwitcher: NSViewRepresentable {
    @Binding var selection: Int
    let labels: [String]

    @MainActor
    final class Coordinator: NSObject {
        var selection: Binding<Int>

        init(selection: Binding<Int>) {
            self.selection = selection
        }

        @objc func picked(_ sender: NSSegmentedControl) {
            let index = sender.selectedSegment
            if index >= 0 && sender.isEnabled(forSegment: index) {
                selection.wrappedValue = index
            }
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator(selection: $selection) }

    func makeNSView(context: Context) -> NSSegmentedControl {
        let control = NSSegmentedControl(labels: labels + (labels.count < panels.count ? [""] : []), trackingMode: .selectOne,
                                         target: context.coordinator, action: #selector(Coordinator.picked))
        control.role = .tabs
        control.controlSize = .large
        control.font = .systemFont(ofSize: 12, weight: .semibold)
        control.setAccessibilityLabel("Developer tools")
        if labels.count < panels.count {
            control.setWidth(28, forSegment: labels.count)
            control.setEnabled(false, forSegment: labels.count)
        }
        return control
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSSegmentedControl, context: Context) -> CGSize? {
        CGSize(width: proposal.width ?? nsView.intrinsicContentSize.width, height: 32)
    }

    func updateNSView(_ control: NSSegmentedControl, context: Context) {
        context.coordinator.selection = $selection
        for (slot, label) in labels.enumerated() where control.label(forSegment: slot) != label {
            control.setLabel(label, forSegment: slot)
        }
        if control.selectedSegment != selection { control.selectedSegment = selection }
    }
}
#endif

@available(macOS 12.0, *)
struct DevToolsTabs: View {
    @Binding var selection: String
    @GestureState private var drag: CGFloat?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var count: Int {
        let value = selection.split(separator: ":").first.flatMap { Int($0) } ?? panels.count
        return min(panels.count, max(1, value))
    }

    private var active: Int { selection.split(separator: ":").last.flatMap { Int($0) } ?? 0 }
    private var index: Int { min(active, count - 1) }
    private var visible: [Int] {
        var slots = Array(0..<count)
        slots[index] = active
        return slots
    }

    private func select(_ target: Int) {
        if active != target { selection = "\(count):\(target)" }
    }

    @ViewBuilder
    private var pill: some View {
        #if compiler(>=6.2)
        if #available(macOS 26, *) {
            Capsule().fill(.primary.opacity(0.09)).glassEffect(.regular, in: .capsule)
        } else {
            Capsule().fill(.regularMaterial)
        }
        #else
        Capsule().fill(.regularMaterial)
        #endif
    }

    private func position(_ value: DragGesture.Value, width: CGFloat) -> CGFloat {
        let start = value.startLocation.x / width
        let grabbed = Int(start) == index
        let position = grabbed ? CGFloat(index) + value.translation.width / width : value.location.x / width - 0.5
        return min(max(position, 0), CGFloat(count - 1))
    }

    var body: some View {
        switcher
            .id(count)
            .overlay(alignment: .trailing) {
                if count < panels.count { overflow }
            }
    }

    @ViewBuilder
    private var switcher: some View {
        #if compiler(>=6.4)
        if #available(macOS 27, *) {
            let slots = visible
            PanelSwitcher(selection: Binding(get: { index }, set: { select(slots[$0]) }),
                          labels: slots.map { panels[$0] })
                .controlSize(.large)
        } else {
            legacyTabs
        }
        #else
        legacyTabs
        #endif
    }

    private var overflow: some View {
        Menu {
            Picker("Developer tools", selection: Binding(get: { active }, set: select)) {
                ForEach(panels.indices, id: \.self) { i in
                    Text(panels[i]).tag(i)
                }
            }
            .pickerStyle(.inline)
            .labelsHidden()
        } label: {
            Image(systemName: "chevron.down")
                .font(.system(size: 12, weight: .semibold))
                .frame(width: 30, height: 28)
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .accessibilityLabel("All panels")
        .frame(width: 30)
    }

    private var legacyTabs: some View {
        GeometryReader { bounds in
            let width = max(1, (bounds.size.width - (count < panels.count ? 30 : 0)) / CGFloat(count))
            let position = drag ?? CGFloat(index)
            let held = drag != nil && !reduceMotion
            ZStack(alignment: .leading) {
                Capsule().fill(.primary.opacity(0.075))
                pill
                    .frame(width: max(1, width - (held ? 0 : 3)), height: max(1, bounds.size.height - (held ? 0 : 5)))
                    .frame(width: width)
                    .offset(x: width * position)
                    .animation(held || reduceMotion ? nil : .spring(response: 0.27, dampingFraction: 0.85), value: position)
                    .animation(reduceMotion ? nil : .easeOut(duration: 0.12), value: held)
                HStack(spacing: 0) {
                    ForEach(0..<count, id: \.self) { i in
                        Button { select(visible[i]) } label: {
                            Text(panels[visible[i]])
                                .font(.system(size: 12, weight: .medium))
                                .lineLimit(1)
                                .minimumScaleFactor(0.85)
                                .foregroundStyle(Int(position.rounded()) == i ? Color.primary : Color.primary.opacity(0.72))
                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(i == index ? .isSelected : [])
                    }
                }
                .frame(width: width * CGFloat(count))
                Color.clear
                    .frame(width: width * CGFloat(count))
                    .contentShape(Capsule())
                    .accessibilityHidden(true)
                    .gesture(DragGesture(minimumDistance: 0)
                        .updating($drag) { value, state, _ in
                            state = self.position(value, width: width)
                        }
                        .onEnded { value in
                            select(visible[Int(self.position(value, width: width).rounded())])
                        })
            }
        }
        .padding(2)
    }
}
