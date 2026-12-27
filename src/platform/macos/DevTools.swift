// SPDX-License-Identifier: GPL-3.0-only

import AppKit
import SwiftUI

private let panels = ["Elements", "Console", "Sources"]

#if compiler(>=6.4)
@available(macOS 27, *)
private struct PanelSwitcher: NSViewRepresentable {
    @Binding var selection: String

    @MainActor
    final class Coordinator: NSObject {
        var selection: Binding<String>

        init(selection: Binding<String>) {
            self.selection = selection
        }

        @objc func picked(_ sender: NSSegmentedControl) {
            let index = sender.selectedSegment
            if panels.indices.contains(index) {
                selection.wrappedValue = String(index)
            }
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator(selection: $selection) }

    func makeNSView(context: Context) -> NSSegmentedControl {
        let control = NSSegmentedControl(labels: panels + [""], trackingMode: .selectOne,
                                         target: context.coordinator, action: #selector(Coordinator.picked))
        control.role = .tabs
        control.controlSize = .large
        control.font = .systemFont(ofSize: 12, weight: .semibold)
        control.setAccessibilityLabel("Developer tools")
        control.setWidth(28, forSegment: panels.count)
        control.setEnabled(false, forSegment: panels.count)
        return control
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSSegmentedControl, context: Context) -> CGSize? {
        CGSize(width: proposal.width ?? nsView.intrinsicContentSize.width, height: 32)
    }

    func updateNSView(_ control: NSSegmentedControl, context: Context) {
        context.coordinator.selection = $selection
        let index = Int(selection) ?? 0
        if control.selectedSegment != index { control.selectedSegment = index }
    }
}
#endif

@available(macOS 12.0, *)
struct DevToolsTabs: View {
    @Binding var selection: String
    @GestureState private var drag: CGFloat?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var index: Int { Int(selection) ?? 0 }

    private func select(_ target: Int) {
        if index != target { selection = String(target) }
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
        return min(max(position, 0), CGFloat(panels.count - 1))
    }

    var body: some View {
        #if compiler(>=6.4)
        if #available(macOS 27, *) {
            PanelSwitcher(selection: $selection)
                .controlSize(.large)
                .overlay(alignment: .trailing) {
                    Menu {
                        Picker("Developer tools", selection: $selection) {
                            ForEach(panels.indices, id: \.self) { i in
                                Text(panels[i]).tag(String(i))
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
        } else {
            legacyTabs
        }
        #else
        legacyTabs
        #endif
    }

    private var legacyTabs: some View {
        GeometryReader { bounds in
            let width = max(1, bounds.size.width / CGFloat(panels.count))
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
                    ForEach(panels.indices, id: \.self) { i in
                        Button { select(i) } label: {
                            Text(panels[i])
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
                Color.clear
                    .contentShape(Capsule())
                    .accessibilityHidden(true)
                    .gesture(DragGesture(minimumDistance: 0)
                        .updating($drag) { value, state, _ in
                            state = self.position(value, width: width)
                        }
                        .onEnded { value in
                            select(Int(self.position(value, width: width).rounded()))
                        })
            }
        }
        .padding(2)
    }
}
