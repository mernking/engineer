# ENGINEER

### Open-Source Engineering Simulation Platform

**Project name:** Engineer  
**Project category:** Engineering simulation and virtual commissioning  
**Primary implementation language:** Rust  
**Desktop framework:** Egui  
**3D rendering:** Bevy (wgpu underneath) — see ADR-0001  
**Initial engineering discipline:** Robotics  
**First robot programming language:** C++  
**Second robot programming language:** C  
**Future programming language:** Python  
**Architecture:** Modular, extensible, multi-application  
**Target platforms:** Linux, Windows, macOS  
**Development model:** Open source  
**Development status:** Research and architectural planning

---

# 1\. PROJECT VISION

Engineer is an open-source engineering simulation platform designed to provide a unified environment for designing, programming, testing, and simulating engineering systems.

The long-term objective is to create software capable of simulating complete mechatronic systems, including their mechanical, electrical, electronic, and software components.

Engineer should eventually support:

- Robotics simulation.
- Mechanical engineering simulation.
- Electrical engineering simulation.
- Electronic circuit simulation.
- Embedded systems simulation.
- Industrial automation.
- Control systems.
- Virtual commissioning.
- Complete mechatronic systems.

The platform will initially concentrate on robotics.

However, the architecture must be designed so that introducing additional engineering disciplines does not require rewriting the application.

## 1.1 Core philosophy

Engineer must prioritize engineering functionality and simulation accuracy over visual appearance.

A robot should not simply look like it is moving.

Its joints, links, constraints, actuators, sensors, and physical interactions should eventually behave according to their engineering properties.

The objective is to build a platform where engineers can develop and test systems virtually before implementing them physically.

---

# 2\. PROJECT OBJECTIVES

## 2.1 Primary objectives

1. Develop a fully open-source engineering simulation platform.
2. Provide a professional 3D engineering interface.
3. Support Windows, Linux, and macOS.
4. Support importing existing engineering models.
5. Support compiled robot programming.
6. Provide a shared simulation engine.
7. Support multiple programming languages.
8. Provide a CLI for automation.
9. Provide an MCP server for AI-assisted engineering.
10. Support future engineering extensions.
11. Maintain compatibility with low-end hardware.
12. Establish an extensible plugin architecture.
13. Provide a clear, configurable visual system based on monochrome surfaces and a user-selectable accent color.
14. Ensure the interface remains usable in both dark and light themes without relying on decorative color.
15. Allow users to configure the visual appearance globally through application settings and locally through project settings where appropriate.

## 2.2 Initial objectives

The first functional release must allow users to:

1. Create engineering projects.
2. Import URDF robot models.
3. Display robots in a 3D environment.
4. Inspect robot links and joints.
5. Control individual joints.
6. Create and configure simulated environments.
7. Write C++ robot programs.
8. Compile programs inside Engineer.
9. Execute compiled programs in the simulation.
10. Interact with the simulated environment.
11. Save and reopen projects.
12. Configure the application's theme mode and accent color.
13. Use the interface in a monochrome dark, monochrome light, or system-matched appearance with a selected accent color.

The initial release will prioritize functional simulation and robot programming.

Advanced physical accuracy will be progressively improved.

---

# 3\. SYSTEM ARCHITECTURE

Engineer will consist of three primary applications sharing one central simulation core.

``` text
ENGINEER
│
├── Engineer Desktop
│   ├── Egui UI
│   ├── Theme and Appearance System
│   ├── 3D Viewport
│   ├── Scene Explorer
│   ├── Properties Panel
│   ├── Programming Environment
│   ├── Compiler Interface
│   └── Simulation Controls
│
├── Engineer CLI
│   ├── Project Management
│   ├── Robot Importing
│   ├── Model Validation
│   ├── Compilation
│   ├── Simulation Execution
│   └── Automation
│
├── Engineer MCP
│   ├── Project Inspection
│   ├── Robot Inspection
│   ├── Simulation Control
│   ├── Engineering Operations
│   └── Validation
│
└── Engineer Core
    ├── Project System
    ├── World System
    ├── Robot System
    ├── Joint System
    ├── Physics Integration
    ├── Control System
    ├── Sensor System
    ├── Programming SDK
    ├── Simulation Runtime
    ├── Theme Configuration Model
    └── Plugin System
```

## 3.1 Shared core requirement

The desktop application, CLI, and MCP server must use the same Engineer Core.

We must not create three independent simulation implementations.

For example, a simulation executed through the CLI must use the same simulation logic as one executed through the desktop application.

The same applies to MCP operations.

This requirement is fundamental to the architecture.

## 3.2 Shared appearance configuration

The visual system should be implemented as a reusable appearance layer rather than as isolated styling inside individual screens.

The appearance layer should provide:

- Theme mode selection.
- Monochrome color tokens.
- Accent color selection.
- Contrast-aware text and icon colors.
- Component state colors.
- Selection and focus indicators.
- Warning, error, and success states.
- Viewport overlay colors.
- Code editor syntax colors.
- Chart and visualization colors.
- Accessibility validation.

The appearance system must expose semantic design tokens instead of allowing individual components to define arbitrary colors.

For example, components should request tokens such as:

- `background_primary`.
- `background_secondary`.
- `surface`.
- `surface_elevated`.
- `border`.
- `text_primary`.
- `text_secondary`.
- `text_muted`.
- `accent`.
- `accent_hover`.
- `accent_active`.
- `selection`.
- `focus`.
- `warning`.
- `error`.
- `success`.

This ensures that changing the accent color updates the entire interface consistently.

---

# 4\. TECHNOLOGY STACK

The following technologies are initial candidates.

Final selection requires technical research and compatibility testing.

| Component | Proposed technology |
| --- | --- |
| Core language | Rust |
| GUI | Egui |
| 3D rendering | Bevy (wgpu underneath, ADR-0001) |
| Physics | Rapier or a suitable robotics physics engine |
| Model importing | URDF parser |
| Kinematics | Robotics-compatible kinematics library |
| C++ compilation | Clang/LLVM or GCC |
| C compilation | Clang/LLVM or GCC |
| C++ SDK | Native C++ SDK |
| C SDK | Native C API |
| CLI | Clap |
| MCP | Rust MCP implementation |
| Serialization | Serde |
| Project configuration | JSON or equivalent |
| Build system | Cargo |
| Theme configuration | Serde-serializable appearance model |
| Color processing | Color-space-aware contrast and palette utilities |

## 4.1 Technology selection requirements

Every dependency must be evaluated for:

- Performance.
- Cross-platform support.
- Open-source licensing.
- Maintenance.
- Community activity.
- API stability.
- Memory consumption.
- Integration complexity.
- Suitability for engineering simulation.
- Support for deterministic and configurable visual rendering.
- Accessibility and contrast handling where applicable.

We must not select a technology simply because it is popular.

In particular, the physics engine must be evaluated for articulated robotics, collision detection, contact simulation, and numerical stability.

---

# 5\. ENGINEER CORE

Engineer Core is the foundation of the entire platform.

It must be independent of the desktop interface.

Its responsibility is to manage engineering objects, simulation execution, and interactions between different components.

## 5.1 Project system

The project system will manage:

- Project creation.
- Project loading.
- Project saving.
- Project configuration.
- Asset management.
- Robot models.
- Simulation environments.
- Programming files.
- Simulation results.
- Project-level appearance preferences where supported.

Project-level appearance settings should be optional and should not unexpectedly override a user's global application preferences.

Projects should be portable across supported platforms.

## 5.2 World system

The World System represents the complete simulated environment.

This is particularly important because Engineer must eventually simulate more than isolated robots.

The world should contain:

- Robots.
- Mechanical objects.
- Static objects.
- Moving objects.
- Sensors.
- Actuators.
- Environmental properties.
- Simulation constraints.
- Physical interactions.

Every object should have an identifiable representation within the simulation.

The world system must support object creation, deletion, modification, inspection, and interaction.

## 5.3 Robot system

The robot system will represent robots as collections of links, joints, and associated components.

It must support:

- Links.
- Revolute joints.
- Prismatic joints.
- Continuous joints.
- Fixed joints.
- Joint limits.
- Joint axes.
- Visual geometry.
- Collision geometry.
- Mass properties.
- Inertial properties.
- Joint damping.
- Joint friction.

Additional joint types and constraints can be introduced as required.

## 5.4 Simulation runtime

The simulation runtime coordinates:

- Simulation time.
- World updates.
- Physics updates.
- Robot controllers.
- Sensor updates.
- Program execution.
- Event processing.

It should support a fixed simulation timestep independently of the rendering frequency.

It must also support pausing, resetting, stepping, and restarting simulations.

## 5.5 Appearance configuration model

The appearance configuration should be represented as structured data that can be loaded, validated, saved, and applied consistently.

The model should support:

- Theme mode: dark, light, or system.
- Accent color: user-selected color value.
- Accent color source: application default, project override, or custom value.
- Optional high-contrast mode.
- Reduced-motion preference where applicable.
- UI density preference.
- Viewport background preference.
- Code editor theme preference.
- Reset-to-default behavior.

The system should distinguish between:

- Semantic colors required for meaning, such as errors and warnings.
- Decorative colors, which should remain monochrome unless the user selects an accent.
- Simulation visualization colors, which may require additional colors to distinguish physical data, sensor output, trajectories, or analysis results.

The default interface should remain black, white, and grayscale with one accent color. Additional colors should be introduced only when they communicate engineering information that cannot be represented clearly through grayscale, line style, shape, labels, or the selected accent.

---

# 6\. ENGINEER DESKTOP

Engineer Desktop is the primary graphical application.

It will use Rust and Egui for the interface.

The 3D environment will use Bevy (which renders through wgpu) inside the egui
shell — see ADR-0001.

## 6.1 Interface design

The interface should follow professional engineering application conventions.

The visual language should be restrained, technical, and information-dense without becoming visually cluttered.

The default interface should use a monochrome foundation:

- Near-black or dark-gray backgrounds in dark mode.
- White or near-white backgrounds in light mode.
- Gray surfaces for panels, cards, toolbars, and secondary regions.
- Gray borders and dividers.
- White or near-black primary text depending on theme.
- Muted gray secondary text.
- One configurable accent color for interaction and emphasis.

The accent color should be used consistently for:

- Active navigation items.
- Selected objects.
- Focus indicators.
- Primary buttons.
- Slider handles.
- Tabs and active panels.
- Progress indicators.
- Timeline position.
- Code editor cursor and selection.
- Links and interactive controls.
- Viewport selection outlines.
- Important state indicators.

The accent color should not be used as a general background color across large areas. Large accent surfaces can reduce readability and make the interface visually noisy.

The main interface will contain:

### Application shell

The application shell provides the persistent structure of Engineer Desktop.

It should include:

- A top application bar or menu region.
- Project name and project state.
- Main workspace navigation.
- Window controls appropriate to the operating system.
- Access to application settings.
- Access to project settings.
- Notifications and validation messages.
- Optional command search or command palette.

The shell should remain visually quiet so that the 3D viewport, code editor, and engineering data remain the primary focus.

### Main workspace

The main workspace should support dockable or configurable panels while maintaining a predictable default layout.

The default layout should include:

- Scene Explorer on the left.
- 3D Viewport in the center.
- Properties Panel on the right.
- Simulation and output panels along the bottom.
- Optional programming workspace accessible through a tab, split view, or workspace switcher.

Users should be able to resize panels, collapse secondary regions, and restore the default layout.

### 3D Viewport

The main workspace where users interact with the simulated environment.

The viewport should provide:

- Orbit, pan, and zoom controls.
- Camera presets.
- Orthographic and perspective modes.
- Grid display.
- Axis indicators.
- Object selection.
- Multi-selection where applicable.
- Selection outlines using the configured accent color.
- Transform handles.
- Measurement tools.
- Collision and visual geometry toggles.
- Sensor visualization toggles.
- Joint limit visualization.
- Coordinate frame display.
- Simulation overlays.
- Viewport statistics.
- Rendering quality controls.
- Optional dark, light, or neutral viewport background.

The viewport should use a restrained grayscale rendering style by default. The selected accent color may be used for selected objects, active manipulators, highlighted joints, and interaction feedback.

Engineering visualization modes may use additional colors when necessary, such as:

- Heat maps.
- Force and torque magnitude.
- Collision states.
- Sensor intensity.
- Trajectory comparison.
- Error fields.
- Material or electrical state visualization.

These colors should be documented, configurable where practical, and designed to remain distinguishable for users with color-vision deficiencies.

### Scene Explorer

Displays the complete hierarchy of the simulation world.

For example:

``` text
World
│
├── Robot_01
│   ├── Base_Link
│   ├── Shoulder_Link
│   ├── Elbow_Link
│   ├── Wrist_Link
│   └── Joints
│
├── Conveyor_01
│
├── Sensor_01
│
└── Environment
```

The Scene Explorer should provide:

- Hierarchical object navigation.
- Expand and collapse controls.
- Search and filtering.
- Object visibility toggles.
- Lock controls.
- Selection synchronization with the viewport.
- Object type indicators.
- Status indicators for warnings or invalid objects.
- Context menus for supported operations.
- Drag-and-drop organization where technically appropriate.
- Clear distinction between selected, hovered, focused, hidden, and disabled states.

The selected row should use the configured accent color in a restrained way, such as an accent edge, indicator, or low-opacity background, rather than a large saturated fill.

### Properties Panel

Displays the properties of selected objects.

The panel should organize information into clear sections, such as:

- Identity.
- Transform.
- Geometry.
- Physical properties.
- Joint configuration.
- Sensors.
- Actuators.
- Materials.
- Constraints.
- Runtime state.
- Validation messages.

The panel should support:

- Editable fields.
- Unit labels.
- Numeric validation.
- Reset controls.
- Copy and paste values.
- Expandable sections.
- Read-only runtime values.
- Tooltips and engineering explanations.
- Inline error messages.
- Search within properties.
- Consistent field alignment.

The accent color should identify focused fields, active controls, and modified values without overwhelming the panel.

### Programming Environment

Provides an internal code editor for writing C++ and C programs.

The editor should include:

- File navigation.
- Tabs.
- Syntax highlighting.
- Line numbers.
- Code folding.
- Search and replace.
- Diagnostics.
- Build commands.
- Run commands.
- Output navigation.
- Cursor and selection indicators.
- Optional minimap.
- Configurable font and editor density.
- Theme integration with the global appearance system.

The code editor should use a mostly monochrome syntax theme with the configured accent color used for active elements, cursor state, selections, and important syntax categories. Additional syntax colors may be used sparingly to preserve code readability.

### Compiler Panel

Displays compilation status, warnings, errors, and build output.

It should provide:

- Build configuration selection.
- Compiler selection.
- Target language.
- Build mode.
- Build progress.
- Error and warning counts.
- Clickable diagnostics.
- Expandable compiler output.
- Clear distinction between errors, warnings, informational messages, and successful builds.
- Access to compiler configuration.
- Execution status after a successful build.

Errors and warnings should not rely on color alone. They should include icons, labels, and text descriptions.

### Simulation Controls

Provides:

- Start.
- Stop.
- Pause.
- Resume.
- Reset.
- Single-step execution.
- Simulation speed configuration.
- Fixed timestep configuration.
- Real-time factor display.
- Current simulation time.
- Frame and physics update statistics.

The primary simulation state should be visible through text and iconography as well as the accent color.

For example:

- Running: labeled state with a play icon.
- Paused: labeled state with a pause icon.
- Stopped: labeled state with a stop icon.
- Error: labeled state with an error icon and diagnostic message.

### Console

Displays application messages, simulation output, and program execution logs.

The console should support:

- Log filtering.
- Severity filtering.
- Search.
- Copying output.
- Clearing logs.
- Timestamp display.
- Source identification.
- Expandable error details.
- Automatic navigation to related objects or source lines.

The console should use grayscale by default, with semantic state indicators for errors, warnings, and successful operations. These indicators must include icons or labels so that meaning is not conveyed by color alone.

### Status bar

The status bar should provide compact information such as:

- Project state.
- Current simulation state.
- Simulation time.
- Active compiler configuration.
- Rendering performance.
- Memory usage where available.
- Validation status.
- Background task progress.

It should remain low contrast and unobtrusive while preserving readability.

## 6.2 Interface requirements

- Professional engineering layout.
- Keyboard and mouse support.
- Configurable workspace.
- Object selection.
- Properties inspection.
- Undo and redo where applicable.
- Error reporting.
- Adjustable rendering quality.
- Responsive interface.
- Low-end hardware compatibility.
- Dark and light theme modes.
- Monochrome visual foundation.
- User-selectable accent color.
- System theme detection where supported.
- Accessible contrast ratios.
- Keyboard-visible focus states.
- No reliance on color alone for status or validation.
- Consistent appearance across all major panels.
- Appearance settings available from application settings.
- Optional project-level appearance overrides.
- Reset controls for appearance preferences.
- Preview of theme and accent changes before applying them where practical.

## 6.3 Application settings and appearance settings

Application settings should include a dedicated General or Appearance section.

The settings should provide:

### Theme mode

- Dark.
- Light.
- System default.

### Accent color

Users should be able to select:

- A predefined accent color.
- A custom color through a color picker.
- A hexadecimal color value.
- An RGB or HSL value where appropriate.
- A reset-to-default option.

The interface should preview the selected accent color across representative controls, including:

- Buttons.
- Selection states.
- Sliders.
- Tabs.
- Focus indicators.
- Viewport selection.
- Code editor elements.

### Accent color validation

The application should evaluate the selected accent color for:

- Text contrast.
- Icon contrast.
- Visibility against dark surfaces.
- Visibility against light surfaces.
- Visibility in selected and hovered states.
- Compatibility with disabled and inactive states.

If the selected color does not provide sufficient contrast, Engineer should adjust the presentation automatically, such as by changing text color, adding a border, modifying opacity, or using a derived lighter or darker accent variant.

The application should warn users when a custom color may reduce readability, but it should avoid unnecessarily blocking customization.

### Monochrome intensity

Users may optionally configure the grayscale range, such as:

- High-contrast monochrome.
- Standard monochrome.
- Soft monochrome.

This setting should adjust surface and border separation without changing the selected accent color.

### UI density

Users may select:

- Compact.
- Standard.
- Comfortable.

This should affect spacing, panel padding, row height, and control density without changing the overall visual language.

### Viewport appearance

Users may configure:

- Viewport background.
- Grid visibility.
- Grid contrast.
- Axis visibility.
- Selection outline strength.
- Overlay opacity.
- Rendering quality.

### Project appearance behavior

Users should be able to choose whether a project:

- Uses the application appearance.
- Stores a project-specific appearance.
- Uses a project appearance only for viewport and simulation visualization.
- Prompts before applying project appearance settings.

Global application settings should remain the default unless the user explicitly enables project overrides.

## 6.4 Appearance behavior and state design

Every interactive component should define visual states for:

- Default.
- Hovered.
- Focused.
- Pressed.
- Selected.
- Disabled.
- Loading.
- Invalid.
- Warning.
- Error.
- Success.

These states should be distinguishable through a combination of:

- Surface value.
- Border value.
- Iconography.
- Text labels.
- Shape or position.
- The configured accent color.
- Motion only where appropriate and user settings permit.

The interface should avoid using saturated colors for every state. The accent color should remain the primary interaction color, while semantic colors should be reserved for engineering meaning and system feedback.

---

# 7\. INTERNAL ROBOT PROGRAMMING SYSTEM

This is one of the most important components of Engineer.

Users must be able to write actual programs that control simulated robots and interact with the entire simulated environment.

The programming environment will support compiled native code.

## 7.1 Programming language priority

The implementation order is:

1. C++.
2. C.
3. Python.

C++ is the first priority.

C follows after the C++ programming interface is established.

Python will be introduced later.

## 7.2 C++ programming support

Engineer will provide an internal C++ programming environment.

Users should be able to:

1. Create a C++ source file.
2. Write robot programs.
3. Access the Engineer SDK.
4. Compile their source code.
5. Execute the compiled program.
6. Observe robot behavior.
7. Inspect program output.
8. Debug compilation and execution errors.

Compilation should happen without requiring users to manually leave the application.

The application will manage the compilation process and report the results.

## 7.3 C programming support

C will use a dedicated C API built around the same underlying simulation functionality.

The C API should expose:

- Robot access.
- Joint control.
- Sensor readings.
- World inspection.
- Simulation time.
- Object interaction.
- Program execution callbacks.

The C API must not implement a separate simulation engine.

It should act as an interface to Engineer Core.

## 7.4 Compiler architecture

The proposed compilation architecture is:

``` text
User Source Code
       │
       ▼
Engineer Code Editor
       │
       ▼
Compiler Manager
       │
       ├── C++ Compiler
       │
       └── C Compiler
       │
       ▼
Compiled Program
       │
       ▼
Execution Runtime
       │
       ▼
Engineer SDK
       │
       ▼
Engineer Core
       │
       ▼
Simulated World
```

We will investigate Clang/LLVM and GCC.

The compiler manager should support:

- Source file management.
- Compilation configuration.
- Compiler selection.
- Build output.
- Error reporting.
- Debug builds.
- Release builds.
- SDK linking.

Compiled programs should execute in an isolated process or another carefully controlled execution environment.

They must not be allowed to corrupt the main application through unrestricted memory access.

## 7.5 Programming SDK

Engineer will provide an official programming SDK.

The SDK will expose a stable interface to the simulation environment.

### Robot operations

- Find a robot.
- Inspect robot properties.
- List robot joints.
- Read joint positions.
- Control joint positions.
- Control joint velocities.
- Apply joint torque.

### World operations

- Inspect the simulated world.
- Find objects.
- Read object positions.
- Read object orientations.
- Interact with supported objects.
- Observe object state.

### Sensor operations

- Read encoder measurements.
- Read IMU measurements.
- Read force and torque measurements.
- Read camera data.
- Read proximity measurements.

### Simulation operations

- Access simulation time.
- Read simulation state.
- Register callbacks.
- Receive simulation events.
- Coordinate program execution.

These APIs will be introduced progressively.

## 7.6 Example C++ program

The following illustrates the intended programming experience.

``` cpp
#include <engineer/engineer.hpp>

int main() {

    engineer::Simulation sim;

    auto robot = sim.get_robot("Robot_01");

    auto joint = robot.get_joint("joint_1");

    joint.set_position(1.57);

    sim.run();

    return 0;
}
```

This is illustrative pseudocode. The final API will be established after the core architecture is implemented.

The objective is to make robot programming accessible while preserving the ability to write sophisticated engineering programs.

---

# 8\. ROBOT MODEL IMPORTING

URDF will be the initial robot model format.

The importer must understand:

- Robot links.
- Joint definitions.
- Joint types.
- Joint limits.
- Joint axes.
- Visual geometry.
- Collision geometry.
- Inertial properties.
- Mesh resources.
- Materials.
- Robot hierarchy.

## 8.1 Additional format support

We will investigate:

- Xacro.
- SDFormat.
- Additional robot model formats.

## 8.2 Sensor support

URDF does not natively describe every possible sensor configuration.

Engineer will therefore implement its own extensible sensor configuration system.

Initial sensor candidates:

- IMU.
- Camera.
- Depth camera.
- LiDAR.
- Joint encoder.
- Force/torque sensor.
- Contact sensor.
- Proximity sensor.

Custom sensors should eventually be supported through plugins.

---

# 9\. PHYSICS AND ROBOTICS SIMULATION

The initial version will prioritize working robot models and functional joint controls.

Advanced physics will be introduced progressively.

## 9.1 Initial capabilities

- Robot loading.
- Joint visualization.
- Joint position control.
- Joint velocity control.
- Joint constraints.
- Basic simulation execution.

## 9.2 Advanced capabilities

- Forward kinematics.
- Inverse kinematics.
- Rigid-body dynamics.
- Gravity.
- Collision detection.
- Contact response.
- Friction.
- Motor dynamics.
- Actuator limitations.
- Force and torque calculations.
- Advanced control algorithms.

## 9.3 Accuracy validation

Every major simulation feature must have automated tests.

We should compare simulation results against analytical calculations and established reference results.

We must not describe a feature as physically accurate merely because it produces visually convincing behavior.

---

# 10\. SENSOR SIMULATION

Engineer will provide a modular sensor framework.

Every sensor should have:

- Configuration.
- Sampling frequency.
- Measurement interface.
- Update mechanism.
- Noise configuration where applicable.
- Calibration parameters where applicable.

The framework must allow additional sensor types to be implemented without changing the entire simulation engine.

---

# 11\. ENGINEER CLI

Engineer CLI provides access to the project and simulation systems without requiring the graphical application.

It is intended for:

- Automation.
- Development.
- Testing.
- Batch simulation.
- Compilation.
- Model validation.

Proposed commands:

``` bash
engineer project create my-project
```

``` bash
engineer project validate ./my-project
```

``` bash
engineer robot import ./robot.urdf
```

``` bash
engineer robot inspect ./robot.urdf
```

``` bash
engineer build --language cpp
```

``` bash
engineer build --language c
```

``` bash
engineer simulation run ./my-project
```

``` bash
engineer simulation validate ./my-project
```

``` bash
engineer simulation export ./my-project
```

The CLI must use the shared Engineer Core.

It should support headless simulation and machine-readable output.

---

# 12\. ENGINEER MCP SERVER

Engineer MCP will provide structured access to Engineer through the Model Context Protocol.

Its purpose is to enable AI assistants to interact with engineering projects and simulations.

## 12.1 Architecture

``` text
AI Assistant
     │
     ▼
MCP Protocol
     │
     ▼
Engineer MCP Server
     │
     ▼
Engineer Core
     │
     ├── Project System
     ├── Robot System
     ├── World System
     ├── Simulation System
     └── Validation System
```

## 12.2 Initial tools

Project:

- create\_project
- open\_project
- inspect\_project
- validate\_project

Robotics:

- import\_robot
- inspect\_robot
- list\_robot\_joints
- inspect\_joint

World:

- inspect\_world
- list\_objects
- inspect\_object

Simulation:

- start\_simulation
- pause\_simulation
- reset\_simulation
- inspect\_simulation\_state

Control:

- set\_joint\_position
- set\_joint\_velocity
- set\_joint\_torque
- execute\_robot\_program

Validation:

- validate\_robot\_model
- validate\_simulation
- inspect\_simulation\_errors

MCP operations must use the same capabilities available through the desktop application and CLI.

## 12.3 MCP security

The MCP server must distinguish between:

- Read-only operations.
- Project modifications.
- Simulation execution.
- Program compilation.
- External code execution.

Destructive operations and arbitrary code execution must require appropriate permissions.

---

# 13\. PROJECT FORMAT

Engineer will use a structured project format.

The project should contain:

``` text
my-project/
│
├── engineer.json
│
├── robots/
│   └── robot_01/
│       ├── robot.urdf
│       └── meshes/
│
├── world/
│   └── environment.json
│
├── programs/
│   ├── cpp/
│   │   └── main.cpp
│   │
│   └── c/
│       └── main.c
│
├── assets/
│
├── builds/
│
├── simulations/
│
└── logs/
```

The project format must support relative asset references and portable project storage.

Generated build files should be reproducible from the original source files and build configuration.

Project appearance overrides, if enabled, should be stored in a dedicated configuration section rather than being mixed into simulation or robot data.

For example:

``` json
{
  "appearance": {
    "mode": "dark",
    "accent": "#3B82F6",
    "use_project_override": false
  }
}
```

The exact schema will be established during implementation.

---

# 14\. PERFORMANCE AND LOW-END HARDWARE

Engineer must be designed for computers with limited hardware resources.

Performance is a core requirement, not an afterthought.

## 14.1 Performance principles

- Efficient memory management.
- Multithreaded simulation where appropriate.
- Adjustable rendering quality.
- Efficient model loading.
- Configurable physics resolution.
- Independent rendering and simulation frequencies.
- Headless simulation.
- Avoid unnecessary background tasks.
- Avoid expensive visual effects by default.
- Keep theme changes lightweight and independent from simulation execution.
- Avoid rebuilding the entire interface when only one appearance token changes.

## 14.2 Simulation timing

Physics updates should use a configurable fixed timestep.

Rendering should operate independently.

For example:

- Physics: 120 updates per second.
- Rendering: 30–60 frames per second.

These are example configurations, not mandatory fixed values.

The application should adapt to the available hardware without silently compromising simulation correctness.

## 14.3 Benchmarking

We will measure:

- Application startup.
- Model loading time.
- Memory consumption.
- CPU utilization.
- GPU utilization.
- Physics update time.
- Rendering performance.
- Program execution overhead.
- Theme switching time.
- Workspace layout restoration time.
- UI responsiveness while loading and simulating.

---

# 15\. CROSS-PLATFORM DEVELOPMENT

The primary targets are:

- Linux.
- Windows.
- macOS.

The shared simulation core must remain platform-independent wherever possible.

The compiler manager must support platform-specific compiler discovery and configuration.

The appearance system must account for platform conventions without abandoning the shared monochrome and accent-color design language.

We will also investigate future web support, but browser deployment is not part of the initial release requirements.

---

# 16\. OPEN-SOURCE POLICY

Engineer will be developed as an open-source project.

The project should maintain:

- Public source code.
- Technical documentation.
- Development guidelines.
- Build instructions.
- Contribution guidelines.
- Automated testing.
- Dependency licensing records.
- Appearance and design-token documentation.
- Accessibility and contrast guidelines.
- Theme extension guidelines for plugin developers.

We must review dependency licenses before finalizing the project's license.

The project should eventually support external contributions through a documented development process.

---

# 17\. REPOSITORY STRUCTURE

Proposed initial Rust workspace:

``` text
engineer/
│
├── apps/
│   ├── engineer-desktop/
│   ├── engineer-cli/
│   └── engineer-mcp/
│
├── crates/
│   ├── engineer-core/
│   ├── engineer-project/
│   ├── engineer-world/
│   ├── engineer-robot/
│   ├── engineer-physics/
│   ├── engineer-kinematics/
│   ├── engineer-control/
│   ├── engineer-sensors/
│   ├── engineer-renderer/
│   ├── engineer-compiler/
│   ├── engineer-runtime/
│   ├── engineer-sdk/
│   ├── engineer-scripting/
│   ├── engineer-theme/
│   └── engineer-ui/
│
├── sdk/
│   ├── cpp/
│   └── c/
│
├── docs/
│   ├── architecture/
│   ├── research/
│   ├── specifications/
│   ├── api/
│   ├── design/
│   └── development/
│
├── examples/
│   ├── robots/
│   ├── programs/
│   └── simulations/
│
├── tests/
│   ├── unit/
│   ├── integration/
│   ├── simulation/
│   ├── validation/
│   └── appearance/
│
├── Cargo.toml
├── README.md
├── CONTRIBUTING.md
└── LICENSE
```

The structure can evolve as implementation requirements become clearer.
Superseded by ADR-0002 (three-crate layout) as of the rebuild; the broader
directory layout above still applies.

---

# 18\. DEVELOPMENT ROADMAP

## PHASE 0 — Research and architecture

- Research Rust robotics physics engines.
- Compare URDF parsers.
- Research kinematics libraries.
- Evaluate Egui and wgpu integration.
- Investigate C++ and C compiler integration.
- Design the shared simulation core.
- Design the programming SDK.
- Establish project conventions.
- Define the appearance token system.
- Define dark, light, and system theme behavior.
- Define accent color storage and validation.
- Research accessible contrast requirements.
- Design application-level and project-level appearance settings.

**Deliverable:** Approved technical architecture, technology decisions, and initial visual design specification.

## PHASE 1 — Application foundation

- Create the Rust workspace.
- Implement project management.
- Create the Egui application.
- Establish the rendering architecture.
- Implement the world system.
- Establish the shared simulation core.
- Implement the initial theme and appearance system.
- Implement dark and light monochrome themes.
- Add configurable accent color.
- Add application settings for appearance.
- Add workspace layout persistence.

**Deliverable:** An application capable of creating and displaying basic simulation projects with configurable monochrome appearance.

## PHASE 2 — Robotics foundation

- Implement URDF importing.
- Load robot models.
- Display robot links.
- Implement joint representation.
- Add joint inspection.
- Add manual joint controls.
- Implement the initial simulation loop.
- Add viewport selection and accent-colored interaction states.
- Add validation indicators that do not rely on color alone.

**Deliverable:** A working URDF robot viewer and controller.

## PHASE 3 — C++ programming environment

- Implement the C++ SDK.
- Integrate the compiler manager.
- Implement source file management.
- Add compilation.
- Add program execution.
- Implement simulation callbacks.
- Add program output and error reporting.
- Add execution isolation.
- Integrate the code editor with the appearance system.

**Deliverable:** Users can write, compile, and execute C++ robot programs inside Engineer.

## PHASE 4 — C programming environment

- Implement the C API.
- Add C compilation.
- Support robot and world operations.
- Implement the execution interface.
- Add C programming examples.

**Deliverable:** Users can write, compile, and execute C robot programs.

## PHASE 5 — CLI and MCP

- Implement project commands.
- Implement robot commands.
- Implement compilation commands.
- Implement headless simulation.
- Implement MCP server.
- Add simulation inspection tools.
- Add permission controls.
- Add appearance configuration inspection where appropriate.
- Ensure CLI and MCP can validate project appearance configuration without requiring the desktop application.

**Deliverable:** Engineer can be operated through its GUI, CLI, and MCP interface.

## PHASE 6 — Physics and sensors

- Improve rigid-body dynamics.
- Add collision response.
- Add gravity.
- Add contact simulation.
- Implement sensor simulation.
- Improve actuator models.
- Introduce accuracy benchmarks.
- Add engineering visualization modes with documented color semantics.
- Validate visualization accessibility and grayscale fallback behavior.

**Deliverable:** A progressively more physically accurate robotics simulator.

## PHASE 7 — Engineering expansion

- Mechanical engineering systems.
- Electrical circuit simulation.
- Electronic components.
- Motor models.
- Control systems.
- Embedded systems.
- Industrial automation.
- Virtual commissioning.

**Deliverable:** An integrated engineering simulation platform.

---

# 19\. TESTING AND QUALITY ASSURANCE

Testing must be part of development from the beginning.

Every major subsystem must have appropriate tests.

## 19.1 Unit testing

Test individual components, including:

- Robot models.
- Joint calculations.
- Project serialization.
- Simulation state.
- Compiler configuration.
- Sensor interfaces.
- Theme configuration parsing.
- Accent color validation.
- Semantic color token generation.
- Dark and light theme values.
- Contrast calculations.
- Appearance fallback behavior.

## 19.2 Integration testing

Test interactions between:

- Robot models and simulation.
- Simulation and physics.
- Programming SDK and runtime.
- Compiler and execution environment.
- GUI and simulation core.
- CLI and simulation core.
- MCP and simulation core.
- Application settings and appearance system.
- Project settings and appearance overrides.
- Theme changes and workspace components.
- Theme changes and viewport overlays.
- Theme changes and code editor rendering.

## 19.3 Engineering validation

Use analytical reference problems and independently established results wherever possible.

Simulation correctness must be continuously verified.

## 19.4 Visual and accessibility validation

The interface should be tested for:

- Readability in dark mode.
- Readability in light mode.
- Accent visibility on all supported surfaces.
- Keyboard focus visibility.
- Distinction between selected and unselected objects.
- Distinction between warnings, errors, and success states without color alone.
- Usability with grayscale output.
- Usability with common color-vision deficiencies.
- Consistent appearance across supported platforms.
- Performance when switching themes.
- Correct restoration of appearance settings.

---

# 20\. DEVELOPMENT RULES

These rules govern the development of Engineer.

### Rule 1: Research before implementation

Major dependencies and architectural decisions must be investigated before adoption.

### Rule 2: No unsupported technical claims

Every important research conclusion must be supported by documentation, source code, benchmarks, or reproducible tests.

### Rule 3: Shared simulation core

GUI, CLI, and MCP must never maintain separate simulation implementations.

### Rule 4: C++ first

The first internal compiled robot programming language is C++.

### Rule 5: C second

C support follows the establishment of the programming SDK.

### Rule 6: Python later

Python is a future extension, not an initial programming requirement.

### Rule 7: Functional before sophisticated

The first objective is a working robot simulation workflow.

Advanced physics and additional engineering disciplines follow.

### Rule 8: Performance matters

All major features must be considered in relation to low-end hardware.

### Rule 9: Document architectural decisions

Important decisions must be recorded with their alternatives, justification, and consequences.

### Rule 10: Never compromise engineering correctness for visual appearance

Simulation results must be testable and technically defensible.

### Rule 11: Use semantic design tokens

Interface components must use shared semantic appearance tokens rather than arbitrary local colors.

### Rule 12: Monochrome by default

The interface should remain black, white, and grayscale by default, with one configurable accent color used for interaction and emphasis.

### Rule 13: Accent color must be configurable

Users must be able to change the accent color through application settings, with project-level overrides supported only when explicitly enabled.

### Rule 14: Do not rely on color alone

Selection, validation, warnings, errors, and simulation states must also use text, icons, shape, position, or other non-color indicators.

### Rule 15: Preserve readability

Custom accent colors must be evaluated for contrast, and the interface must derive suitable text, border, hover, and active variants when necessary.

### Rule 16: Engineering visualization may use additional colors only when justified

Additional colors may be used for data visualization, analysis, or physical state representation when grayscale and the selected accent cannot communicate the information adequately.

---

# 21\. FIRST RELEASE ACCEPTANCE CRITERIA

The first functional release should demonstrate the following:

1. Engineer launches successfully on Linux.
2. A project can be created and saved.
3. A URDF robot can be imported.
4. The robot appears in the 3D viewport.
5. Robot links and joints can be inspected.
6. Individual joints can be controlled.
7. The simulation world can contain multiple objects.
8. C++ programs can be written inside Engineer.
9. C++ programs can be compiled inside Engineer.
10. Compiled programs can control simulated robots.
11. Programs can interact with supported world objects.
12. The simulation can be paused and resumed.
13. Simulation results can be inspected.
14. The CLI can validate and inspect projects.
15. The MCP server can inspect projects and robots.
16. Core functionality has automated tests.
17. The application supports dark and light monochrome themes.
18. The user can select a custom accent color in application settings.
19. The selected accent color is applied consistently across the main interface.
20. The interface remains readable when using supported accent colors.
21. Selection, focus, warning, error, and simulation states are not communicated through color alone.
22. Appearance settings can be reset to defaults.
23. The application can preserve appearance settings between sessions.

C support will be a subsequent milestone.

---

# 22\. IMMEDIATE DEVELOPMENT TASKS

Our first development session begins with Phase 0.

The initial work will be:

**Task 1:** Inspect the development laptop's hardware and operating system.

**Task 2:** Research available Rust-compatible robotics physics engines.

**Task 3:** Compare URDF parsing libraries.

**Task 4:** Research Egui and wgpu integration.

**Task 5:** Investigate C++ compilation and execution from a Rust application.

**Task 6:** Design the C++ Robot Programming SDK.

**Task 7:** Establish the initial workspace architecture.

**Task 8:** Create the first technical architecture decision records.

**Task 9:** Define the Engineer appearance system, including semantic color tokens, theme modes, and accent color behavior.

**Task 10:** Create initial dark and light monochrome interface specifications.

**Task 11:** Define application settings and project-level appearance override behavior.

**Task 12:** Establish contrast, accessibility, and non-color status-indicator requirements.

We will not rush into implementing the physics engine before understanding the available options.

---

# FINAL PROJECT DEFINITION

Engineer is a Rust-based, cross-platform, open-source engineering simulation platform.

It will provide a professional 3D engineering environment, a shared simulation core, an internal compiled programming environment, a command-line interface, and an MCP server.

Its initial focus is robotics simulation using URDF models and compiled C++ robot programs.

C will follow as the second supported programming language, with Python planned for future development.

The interface will use a restrained black-and-white or grayscale visual foundation with a single configurable accent color. Users will be able to select dark mode, light mode, or system appearance and change the accent color through application settings. Project-level appearance overrides may be supported where useful, while preserving global application preferences by default.

The appearance system will use semantic design tokens, contrast-aware color variants, and non-color indicators for important states. Additional colors will be reserved for engineering data visualization and situations where grayscale and the selected accent cannot communicate information clearly.

The architecture will progressively expand to support mechanical engineering, electrical engineering, electronics, embedded systems, industrial automation, and virtual commissioning.

**The ultimate objective is to make Engineer a unified environment where engineers can design, program, simulate, test, and virtually commission complete engineering systems.**
