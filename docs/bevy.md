Now I understand your vision much better.

You want to build **your own robotics simulation platform**, not simply create a 3D modelling application or fork an existing robotics simulator.

Your idea is to start with a strong 3D animation and simulation foundation, then gradually incubate the robotics systems into it until it becomes a complete robotics environment — something in the category of Webots, but with your own architecture, identity, and capabilities.

That is a very sensible way to approach a large project.

The most important thing is that your foundation must be more than a 3D animation tool. It needs to support the kind of animation that robotics actually requires: articulated mechanisms, joints, constraints, motors, sensors, and eventually physically accurate motion.

## **1. The type of application you should build**

I would describe your project as:

**A cross-platform, extensible robotics simulation studio with an animation-first development approach.**

It should have a 3D viewport and animation system first, then progressively add robotics capabilities.

## **Your application concept**

A new robotics platform, not a Webots clone

[強力模擬引擎 NVIDIA Isaac Sim 現正公開測試中，讓大家有機會能體驗機器模擬引擎的精隨 - 映CG 媒體 | InCG Media](https://images.openai.com/static-rsc-4/cWePVDW1NvRHkE-bOQWzXmYBYQjjsMd6kT0QGJHgnCd_vshemiWaawKxGH_iUQzlTR6FH2fxQAvG1sdNCpGkkbY0y3-dENfmaj1-mVXmNrJdcvgdVgm6eNMN2XrrXo4uUqRzFnvafH9a-SR3fCqb3cqEQTzs2IFL4YoG8BqEIVg?purpose=inline)

[incgmedia.com](https://www.incgmedia.com/all-articles/nvidia-isaac-sim?utm_source=chatgpt.com)

- Build and animate articulated robots.
- Import robot models and mechanical assemblies.
- Animate joints and robot mechanisms.
- Add physics, collisions, sensors, and controllers.
- Support custom extensions and robotics programming.
- Eventually support virtual commissioning and robot control.

The key distinction is that you should build a **robotics-oriented animation system**, not a general character animation system.

A robot animation system needs to understand joint types, joint limits, coordinate frames, inverse kinematics, trajectories, motors, and physical constraints from the beginning.

That is the foundation that will make it possible to incubate the rest of the simulator without having to rebuild the animation system later.

## **2. The best foundations for your robotics platform**

After looking at the animation and robotics requirements together, I would narrow your foundation search to three projects.

[Animation - Fyrox Book](https://images.openai.com/static-rsc-4/cDj7IhKpBUrB6stb5hGJsP1rD6c5cv-iBczz_0-4tO4MXbn7Q0KKLlcPIfnj6Ash0npvl9eRpNECGB4K6llX8yin5OR39g_plLW5Tx8HX5JivegTKP2TRi0-1IeohEWb685Q72qX4xR80d5Ad66k_kq0z2CCflwUkWwPR8Lb2eE?purpose=inline)

## **Fyrox**

Best ready-made editor foundation

A Rust 3D engine with a scene editor, animation system, physics, scene graph, and plugin architecture. It already provides many of the systems you'd otherwise need to create.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://fyrox.rs\&sz=32)

fyrox.rs+1



MIT · Windows, Linux, macOS, mobile and WebAssembly support

[Website](https://fyrox.rs/?utm_source=chatgpt.com) · [Source code](https://github.com/FyroxEngine/Fyrox?utm_source=chatgpt.com)

[Bevy 0.13](https://images.openai.com/static-rsc-4/oXqB8AMfKP2MwW1SYciAEC3gLS_HwpHpl5l-fCXOokAcIfPE-jKCPMGvJi0xf96hMHJXZphY-YE6yw1R_WAfYq74Tp2LNUdXmZrJSDRm_I2soPIjN9HRouccQtjWua51PIHqbJhov7CqHbnFmjp0TBgaQTEogUWpLpJ9P30DCUg?purpose=inline)

## **Bevy**

Best modular foundation

A Rust ECS engine with a flexible renderer, glTF animation, skeletal joints, and broad platform support. Its modular architecture is attractive for a custom application.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://bevy.org\&sz=32)

bevy.org+1



MIT / Apache-2.0 · Desktop, web and mobile

[Website](https://bevy.org/?utm_source=chatgpt.com) · [Source code](https://github.com/bevyengine/bevy?utm_source=chatgpt.com)

[Mujoco 机械臂进行 PBVS 基于位置的视觉伺服思路-CSDN博客](https://images.openai.com/static-rsc-4/YkyPWCajuam-A6pUnCRv-5eqB1QnwNsdEBfEvBB77vSo4x2LX17m_tWA25g1g6yOg6BIcGcOjdZrsf3WtLw7DyOfNmztGRldX3pH0OInB9xQwtp1Sp_fKNpYgQ6dszbj7H4KHYDWObmkY8zsZ9w67hZ6XI1H6G5sjH6j03IZWuA?purpose=inline)

## **MuJoCo**

Best robotics physics foundation

A physics engine specifically designed for articulated systems, robotics, contacts, actuators, and control. It has a C API and supports Windows, Linux, and macOS.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



Apache-2.0 · C/C++ API

[Website](https://mujoco.org/?utm_source=chatgpt.com) · [Source code](https://github.com/google-deepmind/mujoco?utm_source=chatgpt.com)

## **3. How I would structure your own simulator**

I would not make the whole application depend on one game engine. I would separate the systems so you can replace or improve them later.

## **Your Robotics Studio**

Project management · Inspector · Hierarchy · Timeline · Extensions

### **Animation & Robot Scene System**

Robot links · Joint hierarchy · Keyframes · IK · Trajectories

**Rendering**

3D viewport · Materials · Lighting

**Physics**

Dynamics · Contacts · Actuators

**Robotics Extension Layer**

URDF · Sensors · Controllers · ROS 2 · Robot programming

This architecture lets you start with animation and a robot scene, then add physics and robotics features without rewriting the interface or animation tools.

## **4. What I recommend for your project**

For your goal, I would choose between these two paths:

| Path | Foundation     | Best when                                                                                          |
| ---- | -------------- | -------------------------------------------------------------------------------------------------- |
| A    | Fyrox + MuJoCo | You want to start with an existing 3D editor, scene system, and animation tools                    |
| B    | Bevy + MuJoCo  | You want maximum architectural freedom and intend to create your own editor and animation workflow |

My preference for your project is **Path B: Bevy + MuJoCo**, with a custom robotics animation system.

Bevy gives you a cross-platform Rust rendering and application foundation. MuJoCo gives you a mature articulated-body physics engine that you can integrate through its C API.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://bevy.org\&sz=32)

bevy.org+1



Since your existing Engineer plan uses Rust and Iced, you could keep Rust for the application and simulation core, and Iced for the main interface. However, I would prototype the 3D viewport integration early, because combining a separate UI framework with a game-engine renderer adds integration complexity.&#x20;

## **5. Build the animation system first**

Your first milestone should not be a complete simulator. It should be a small but functional robotics animation studio.

[Animating with IK | Bottango Docs](https://images.openai.com/static-rsc-4/ayN-ZnIDyI-fQO3eKg7vn13lGRt7eeFWI5D_qkdPjwFGO5rcqiG5EPetfBhdJDPa5xF93UEM5_kkJ6AlY1yVM51xiAneYL71iiF7LH8SFMPJM9XBdmb6WH-oJfcE8aPuOgfi7-MNK4BXzQISV5BdzHrneupTIZstCj0MbHGzQGI?purpose=inline)

[Weekly Robotics #324](https://images.openai.com/static-rsc-4/Lu3tB9wtQgin7eFVCnVkLRdVQBH4M_N_Sju3wRDAuB9W_WplICn64imRpUUUZEChpKkgMLakM8TqQ94XS1LlnR4Lv2XV2HmPNqYPK6A_829KZf50IjRGyxy36y3aXEcC3S76Zg5ugk8tAOQg5ZLX4lP3ZQHYRDQcjwSBEQ6-UA4?purpose=inline)

[強力模擬引擎 NVIDIA Isaac Sim 現正公開測試中，讓大家有機會能體驗機器模擬引擎的精隨 - 映CG 媒體 | InCG Media](https://images.openai.com/static-rsc-4/cWePVDW1NvRHkE-bOQWzXmYBYQjjsMd6kT0QGJHgnCd_vshemiWaawKxGH_iUQzlTR6FH2fxQAvG1sdNCpGkkbY0y3-dENfmaj1-mVXmNrJdcvgdVgm6eNMN2XrrXo4uUqRzFnvafH9a-SR3fCqb3cqEQTzs2IFL4YoG8BqEIVg?purpose=inline)

11

The first version should include:

1. A 3D viewport with camera controls.
2. A scene hierarchy for links and joints.
3. A robot joint inspector with position, limits, and axis.
4. A timeline with keyframes and playback.
5. Forward kinematics to move the robot correctly.
6. Inverse kinematics for target positioning.
7. Importing a basic URDF robot.
8. Saving and loading robot scenes.

After that, you can add physical dynamics, collisions, actuators, sensors, controllers, and eventually your C++ and C robot programming environment.

**The key architectural decision:** keep robot animation separate from the rendering engine. Your animation system should operate on robot joints and trajectories, while the renderer simply displays the resulting transforms.

That way, you can replace Bevy or improve your rendering system later without losing your robotics animation foundation.

I would make the first demonstrator a six-axis industrial robot arm with a timeline, joint controls, and inverse kinematics. Once that works reliably, you have the foundation of your own robotics simulation platform.


https://bevy.org/
then you use monaco for the humanoid skeletal system. but let focuse on etthing the ui perfect and desktop app.