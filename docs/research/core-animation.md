# Core Animation and the Apple render server: a study for Inuit

Core Animation is Apple's layer-based animation system, the `CALayer`, `CATransaction` and `CAAnimation` classes of the Quartz Core framework on macOS, iOS, iPadOS, Mac Catalyst, tvOS and visionOS.
An app builds a tree of layers, changes their properties, and Core Animation commits the tree, and any animations, to a render server in a separate process, which composites every app's layers into each frame.
This study is based on Apple's documentation, its archived Core Animation Programming Guide, and the transcripts and slides of five Apple talks, all read on 2026-12-21.
There is no public source, and nothing was built or run.

## Facts

| What | Value | Source |
| --- | --- | --- |
| Subject | Core Animation, the layer system of the Quartz Core framework. `CALayer` is declared for iOS, iPadOS, Mac Catalyst, macOS, tvOS and visionOS | [`CALayer`](https://developer.apple.com/documentation/quartzcore/calayer), read 2026-12-21 |
| Source | No public source. The study reads documentation and talks only | See Sources |
| Revision or pages read | Documentation pages and the archived guide, read 2026-12-21. The talks are WWDC23 session 10248, Tech Talks 10855, 10856 and 10857, and the slides of WWDC14 session 419 | See Sources |
| License | Proprietary. The documentation pages carry "Copyright © 2026 Apple Inc. All rights reserved." I did not find or read a license text for the frameworks themselves | [WWDC23 session 10248 page](https://developer.apple.com/videos/play/wwdc2023/10248/), footer, read 2026-12-21 |
| Latest version | Not applicable. The documentation pages carry no version number | The pages read |
| Rust version required | Not applicable. The API is Objective-C and Swift | Declarations on the pages read |
| What it is | "Core Animation provides a general purpose system for animating views and other visual elements of your app ... It achieves this behavior by caching the contents of views into bitmaps that can be manipulated directly by the graphics hardware" | [Core Animation Programming Guide, Core Animation Basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html), read 2026-12-21 |
| The render server | "The render server is a separate process that handles all rendering of the various processes that need to draw to the screen. It composites the layer trees from the apps and the system processes into a final image" | [Understanding user interface responsiveness](https://developer.apple.com/documentation/xcode/understanding-user-interface-responsiveness), read 2026-12-21 |
| Its process name | "The render server is a continuously running process (`backboardd`)" is stated for visionOS | [Understanding the visionOS render pipeline](https://developer.apple.com/documentation/visionos/understanding-the-visionos-render-pipeline), read 2026-12-21 |

## Lessons for Inuit

Core Animation keeps the thing that animates out of the process that can stall.
An app commits a description of its tree and the animations to run, and the render server advances those animations frame by frame from its own clock, without asking the app for another frame.
The model value and the value on screen are separate: the layer tree holds the target, the presentation tree holds what is visible now, and the private render tree is where the frame is produced.
Every commit is atomic, and every layer is, to the compositor, a bitmap plus a few properties.
A renderer that must run in a guest with no GPU can copy the first three ideas in pure data: a committed snapshot, animations evaluated against a clock, and one function that turns model values into presentation values.
The separate process and the private tree are what it should not copy.

## Drawing

**Three trees.** "An app using Core Animation has three sets of layer objects.
    Each set of layer objects has a different role in making the content of your app appear onscreen." Objects in the model layer tree "store the target values for any animations".
    Objects in the presentation tree "contain the in-flight values for any running animations ...
    the objects in the presentation tree reflect the current values as they appear onscreen." "Objects in the render tree perform the actual animations and are private to Core Animation." For every object in the layer tree there is a matching object in the other two trees ([Core Animation Basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html), read 2026-12-21).
    The current API documentation uses the same three names: `CATransaction` groups "multiple layer-tree operations into atomic updates to the render tree" ([`CATransaction`](https://developer.apple.com/documentation/quartzcore/catransaction)), `CALayer.add(_:forKey:)` says "Add the specified animation object to the layer's render tree" ([`add(_:forKey:)`](https://developer.apple.com/documentation/quartzcore/calayer/add(_:forkey:))), and `presentation()` returns "a copy of the presentation layer object that represents the state of the layer as it currently appears onscreen" ([`presentation()`](https://developer.apple.com/documentation/quartzcore/calayer/presentation())).
    All read 2026-12-21.

**A layer is a bitmap plus state.** "A layer merely manages the state information surrounding a bitmap.
    The bitmap itself can be the result of a view drawing itself or a fixed image that you specify." "A layer captures the content your app provides and caches it in a bitmap, which is sometimes referred to as the backing store.
    When you subsequently change a property of the layer, all you are doing is changing the state information associated with the layer object.
    When a change triggers an animation, Core Animation passes the layer's bitmap and state information to the graphics hardware, which does the work of rendering the bitmap using the new information" ([Core Animation Basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html), read 2026-12-21).
    `contents` can be set to a `CGImage`, and then "the layer [uses] your image rather than create a separate backing store" ([`contents`](https://developer.apple.com/documentation/quartzcore/calayer/contents), read 2026-12-21).

**The render loop.** The system runs five phases against each vertical sync: the event phase, the commit phase in the app, then in the render server the render prepare phase and the render execute phase, then display.
    "In the commit phase, your app updates its UI and submits that to the render server for rendering.
    On the next VSYNC, the render server takes that submission, and in the render prepare phase, prepares it for drawing on the GPU.
    In the render execute phase, the GPU draws your UI into a final image" ([Explore UI animation hitches and the render loop](https://developer.apple.com/videos/play/tech-talks/10855), transcript, read 2026-12-21).

**What a commit contains.** In the commit phase the system lays out layers that need layout, parent to child, then draws layers that need display.
    "During the drawing process, every custom drawing layer will receive a texture-backed Core Graphics context which they'll draw into.
    As far as Core Animation is concerned, these layers are now just images.
    And now that all layers have laid out and drawn, the entire altered layer tree is collected and sent to the render server for rendering" ([Tech Talk 10855](https://developer.apple.com/videos/play/tech-talks/10855), transcript, read 2026-12-21).
    "During the commit phase, the view hierarchy will be packaged up recursively and sent to the render server.
    Note that deep view hierarchies will take longer to be packaged up" ([Find and fix hitches in the commit phase](https://developer.apple.com/videos/play/tech-talks/10856), transcript, read 2026-12-21).
    The slides of WWDC14 session 419 show the same four steps, "Layout, Display, Prepare, Commit", with the note "Package up layers and send them to render server.
    Recursive.
    Expensive if layer tree is complex" ([Slides, pages 24 and 29](https://devstreaming-cdn.apple.com/videos/wwdc/2014/419xxli6f60a6bs/419/419_advanced_graphics_and_animation_performance.pdf), read 2026-12-21).

**The render server.** "The render server is a separate process that handles all rendering of the various processes that need to draw to the screen.
    It composites the layer trees from the apps and the system processes into a final image" ([Understanding user interface responsiveness](https://developer.apple.com/documentation/xcode/understanding-user-interface-responsiveness), read 2026-12-21).
    The same page says that compositing layers into a bitmap "doesn't happen inside the app".
    The server has two phases.
    "The render prepare phase is where our layer tree is compiled down into a pipeline of simple operations for the GPU to execute.
    Animations which take place over a couple of frames are also handled here.
    During the render execute phase, the GPU draws the app's layers into a final image ready to be displayed" ([Demystify and eliminate hitches in the render phase](https://developer.apple.com/videos/play/tech-talks/10857), transcript, read 2026-12-21).
    In the prepare phase "the render server iterates through the app's layer tree and prepares a linear pipeline that the GPU can then execute", ordering layers back to front ([Tech Talk 10855](https://developer.apple.com/videos/play/tech-talks/10855), transcript, read 2026-12-21).
    The documentation describes the two steps as CPU and GPU work: "On the CPU, it precomputes the work it needs to render.
    On the GPU, it executes the actual rendering, and renders the new frame into a render buffer" ([Understanding hitches in your app](https://developer.apple.com/documentation/xcode/understanding-hitches-in-your-app), read 2026-12-21).

**Why motion continues while an app stalls.** The animation is committed with the tree and is then run by the server.
    "The render server is responsible for rendering commits for all foreground processes" and multi-frame animations are handled in its prepare phase ([Tech Talk 10857](https://developer.apple.com/videos/play/tech-talks/10857), transcript, read 2026-12-21).
    The WWDC14 slides list the animation as a three-stage process in two columns, Application and Render Server: "1.
    Create animation and update view hierarchy (animateWithDuration:animations:)", "2.
    Prepare and commit animation (layoutSubviews, drawRect:)", "3.
    Render each frame" ([Slides, pages 31 to 34](https://devstreaming-cdn.apple.com/videos/wwdc/2014/419xxli6f60a6bs/419/419_advanced_graphics_and_animation_performance.pdf), read 2026-12-21).
    The Programming Guide says the same in other words: "During the course of an animation, Core Animation does all of the frame-by-frame drawing for you in hardware" ([Core Animation Basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html), read 2026-12-21).

**Where the process runs.** On visionOS "the render server is a continuously running process (`backboardd`) that receives updates from all the running apps and other processes with Core Animation and RealityKit content to display.
    The render server processes the updates and composites them into a single drawable image.
    It sends this combined image to the compositor" ([Understanding the visionOS render pipeline](https://developer.apple.com/documentation/visionos/understanding-the-visionos-render-pipeline), read 2026-12-21).
    I found no Apple page that names the process on macOS; see Not verified.

**Transactions.** "`CATransaction` is the Core Animation mechanism for batching multiple layer-tree operations into atomic updates to the render tree.
    Every modification to a layer tree must be part of a transaction." There are implicit transactions, "created automatically when the layer tree is modified by a thread without an active transaction and ...
    committed automatically when the thread's runloop next iterates", and explicit transactions between `begin()` and `commit()` ([`CATransaction`](https://developer.apple.com/documentation/quartzcore/catransaction), read 2026-12-21).
    `commit()` "Commit[s] all changes made during the current transaction" ([`commit()`](https://developer.apple.com/documentation/quartzcore/catransaction/commit())).
    `flush()` "Flushes any extant implicit transaction" and "Flush is typically called automatically at the end of the current runloop ...
    If your application does not have a runloop, you must call this method explicitly" ([`flush()`](https://developer.apple.com/documentation/quartzcore/catransaction/flush())).
    Both read 2026-12-21.

**How an animation is added.** An app creates a `CAAnimation` subclass such as `CABasicAnimation` or `CAKeyframeAnimation` and calls `CALayer.add(_:forKey:)`, which adds it "to the layer's render tree".
    If the animation's `duration` is zero or negative it takes the transaction's duration or "the default value of `0.25` seconds" ([`add(_:forKey:)`](https://developer.apple.com/documentation/quartzcore/calayer/add(_:forkey:)), read 2026-12-21).
    An additive animation's value "will be added to the current render tree value of the property to produce the new render tree value", and for transforms "the two matrices are concatenated" ([`CAPropertyAnimation.isAdditive`](https://developer.apple.com/documentation/quartzcore/capropertyanimation/isadditive), read 2026-12-21).
    `CAPropertyAnimation` names the property "using a key path that is relative to the layer" ([`CAPropertyAnimation`](https://developer.apple.com/documentation/quartzcore/capropertyanimation), read 2026-12-21).

**Caching a subtree.** `shouldRasterize` makes the layer "rendered as a bitmap in its local coordinate space and then composited to the destination with any other content".
    When it is false, "the layer is composited directly into the destination whenever possible", but filters may still force a rasterisation ([`shouldRasterize`](https://developer.apple.com/documentation/quartzcore/calayer/shouldrasterize), read 2026-12-21).
    `drawsAsynchronously` makes the layer's graphics context "queue[s] drawing commands and execute them on a background thread rather than executing them synchronously" ([`drawsAsynchronously`](https://developer.apple.com/documentation/quartzcore/calayer/drawsasynchronously), read 2026-12-21).

**Sharing content between processes.** The `IOSurface` framework "provides a framebuffer object suitable for sharing across process boundaries.
    It is commonly used to allow applications to move complex image decompression and draw logic into a separate process to enhance security" ([IOSurface](https://developer.apple.com/documentation/iosurface), read 2026-12-21).
    For layer trees there is an older pair of classes: "`CARemoteLayerClient` is a legacy class for cross-process rendering.
    IOSurfaceCreateMachPort(_:) and IOSurfaceCreateXPCObject(_:), available with IOSurface, offer an improved way to perform cross-process rendering" ([`CARemoteLayerClient`](https://developer.apple.com/documentation/quartzcore/caremotelayerclient), [`CARemoteLayerServer`](https://developer.apple.com/documentation/quartzcore/caremotelayerserver), read 2026-12-21).
    A layer can be created "with a remote client ID" ([`init(remoteClientId:)`](https://developer.apple.com/documentation/quartzcore/calayer/init(remoteclientid:)), read 2026-12-21).
    For Metal, "A CAMetalLayer creates a pool of Metal drawable objects (CAMetalDrawable).
    At any given time, one of these drawable objects contains the contents of the layer" ([`CAMetalLayer`](https://developer.apple.com/documentation/quartzcore/cametallayer), read 2026-12-21).
    I did not find an Apple page that says how an ordinary layer's backing store is shared with the render server; see Not verified.

**Deadlines and buffers.** Each frame has a begin time, a commit deadline and a presentation time, "the scheduled time for a given frame to appear onscreen".
    "If the app misses the commit deadline, the render server starts rendering with the next commit deadline ...
    and the frame is late again." A late frame in the app is a commit hitch; work that is on time in the app but late in the server is a render hitch.
    Most devices double-buffer between the render server and the display driver, and the system may switch to triple buffering "to recover from a render hitch" ([Understanding hitches in your app](https://developer.apple.com/documentation/xcode/understanding-hitches-in-your-app), read 2026-12-21).

**What a client must do.** It uses views, or layers that it attaches to views, changes their properties, and lets the implicit transaction commit on the run loop.
    "Layers do not handle events, draw content, participate in the responder chain, or do many other things.
    For this reason, every app must still have one or more views" ([Core Animation Basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html), read 2026-12-21).
    For its own GPU drawing it renders into a `CAMetalLayer` drawable.
    To keep animations smooth it must finish its main thread work before the commit deadline, which is one refresh interval, or about 8.3 ms at 120 Hz ([Understanding hitches in your app](https://developer.apple.com/documentation/xcode/understanding-hitches-in-your-app), read 2026-12-21).

## Text and layout

Core Animation offers `CATextLayer`, "a layer that provides simple text layout and rendering of plain or attributed strings".
Its notes say that it "disables sub-pixel antialiasing when rendering text", because text "can only be drawn using sub-pixel antialiasing when it is composited into an existing opaque background at the same time that it's rasterized" ([`CATextLayer`](https://developer.apple.com/documentation/quartzcore/catextlayer), read 2026-12-21).
Text for views is drawn by the views.
The WWDC14 slides list "String drawing" under the Display step, which is "Usually CPU or memory bound" ([Slides, page 27](https://devstreaming-cdn.apple.com/videos/wwdc/2014/419xxli6f60a6bs/419/419_advanced_graphics_and_animation_performance.pdf), read 2026-12-21).

Layout belongs to the app as well.
A layer's `layoutSublayers()` says: "Subclasses can override this method and use it to implement their own layout algorithm.
Your implementation must set the frame of each sublayer managed by the receiver" ([`layoutSublayers()`](https://developer.apple.com/documentation/quartzcore/calayer/layoutsublayers()), read 2026-12-21).
The system runs that layout in the commit phase: "when the app updates the bounds of a layer, Core Animation also calls setNeedsLayout ...
The system will coalesce these 'need layout' requests and perform them in order during the commit phase ...
from parent to child" ([Tech Talk 10855](https://developer.apple.com/videos/play/tech-talks/10855), transcript, read 2026-12-21).

## Element tree

The layer hierarchy mirrors the view hierarchy: "for an app that enables layers for all of its views, the initial structure of each tree matches the structure of the view hierarchy exactly", and an app may add layers that have no view ([Core Animation Basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html), read 2026-12-21).
Each of the three trees is such a hierarchy. The app changes the model tree only.
It reads the presentation tree through `presentation()`, whose result is "a copy", and whose `sublayers`, `mask` and `superlayer` "return the corresponding objects from the presentation tree (not the model tree)" ([`presentation()`](https://developer.apple.com/documentation/quartzcore/calayer/presentation()), read 2026-12-21).
A layer in the presentation tree finds its model layer with `model()` "only when a transaction involving changes to the presentation layer is in progress" ([`model()`](https://developer.apple.com/documentation/quartzcore/calayer/model()), read 2026-12-21).

Animations are stored on the layer under a string key, and `animationKeys()` and `removeAnimation(forKey:)` manage them ([`CALayer`](https://developer.apple.com/documentation/quartzcore/calayer), topics "Layer animations", read 2026-12-21).
A layer has a `name` for identification ([`CALayer`](https://developer.apple.com/documentation/quartzcore/calayer), topic "Identifying the layer", read 2026-12-21).

## Input

Layers take no part in input: they "do not handle events ...
participate in the responder chain" ([Core Animation Basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html), read 2026-12-21).
Events go to the app's main thread: "The operating system determines which process is responsible for handling the user input event ...
The system puts the event in an app-specific queue, and it's the responsibility of the main thread of the app to pick up the events and process them" ([Understanding user interface responsiveness](https://developer.apple.com/documentation/xcode/understanding-user-interface-responsiveness), read 2026-12-21).

For hit testing, `CALayer.hitTest(_:)` "Returns the farthest descendant of the receiver in the layer hierarchy (including itself) that contains the specified point" ([`hitTest(_:)`](https://developer.apple.com/documentation/quartzcore/calayer/hittest(_:)), read 2026-12-21).
Called on the presentation layer, it "queries the layer objects in the presentation tree", so a hit test follows what is on screen rather than the target values ([`presentation()`](https://developer.apple.com/documentation/quartzcore/calayer/presentation()), read 2026-12-21).

Whether a window keeps moving or a scroll keeps going while an app is stalled is not described in the pages I read; see Not verified.

## Headless rendering

A layer tree can be drawn without the render server.
`CALayer.render(in:)` "Renders the layer and its sublayers into the specified context.
This method renders directly from the layer tree, ignoring any animations added to the render tree" ([`render(in:)`](https://developer.apple.com/documentation/quartzcore/calayer/render(in:)), read 2026-12-21).
`CARenderer` "allows an application to render a layer tree into a Core OpenGL context", can also be created with a Metal texture, and has `beginFrame(atTime:timeStamp:)`, `render()` and `nextFrameTime()` ([`CARenderer`](https://developer.apple.com/documentation/quartzcore/carenderer), read 2026-12-21).
Its overview adds: "For real-time output you should use an instance of NSView to host the layer-tree".
    Both are declared for Apple platforms only, and both need a graphics context to draw into.
    Neither produces the element tree as text, and neither replays input; those are not part of Core Animation.

## Phones, embedded devices and no_std

Nothing here runs without an operating system.
Core Animation is a framework that needs a run loop, a render server process and a display driver ([`CATransaction`](https://developer.apple.com/documentation/quartzcore/catransaction), [Understanding user interface responsiveness](https://developer.apple.com/documentation/xcode/understanding-user-interface-responsiveness), read 2026-12-21).
`IOSurface` is described as "a framebuffer object suitable for sharing across process boundaries" ([IOSurface](https://developer.apple.com/documentation/iosurface), read 2026-12-21).

What a program can call on each layer:

| Layer | Who can reach it | Evidence |
| --- | --- | --- |
| The Quartz Core API | Any app process on an Apple platform. It needs the Objective-C or Swift runtime and the frameworks | [`CALayer`](https://developer.apple.com/documentation/quartzcore/calayer), read 2026-12-21 |
| The render server | No app calls it directly. Apps reach it through a transaction commit | [`CATransaction`](https://developer.apple.com/documentation/quartzcore/catransaction), read 2026-12-21 |
| Shared buffers | An app, through the `IOSurface` framework, which needs the kernel | [IOSurface](https://developer.apple.com/documentation/iosurface), read 2026-12-21 |
| The GPU | An app, through Metal and a `CAMetalLayer`. The render server uses the GPU on the app's behalf | [`CAMetalLayer`](https://developer.apple.com/documentation/quartzcore/cametallayer), [Tech Talk 10857](https://developer.apple.com/videos/play/tech-talks/10857), read 2026-12-21 |
| The display | The render server and the display driver only | [Understanding hitches in your app](https://developer.apple.com/documentation/xcode/understanding-hitches-in-your-app), read 2026-12-21 |

For Inuit in the Space guest, none of these layers exists.
What transfers is the model: a committed tree, animations stored as data with a start time and a duration, and a clock that turns them into presentation values each frame.
All of that can be written in `no_std` Rust with `alloc` and drawn by a CPU painter.

## What Inuit should borrow

1. Model and presentation values.
    Keep the target value on the element and compute what is on screen from the target, the running animations and the current time ([Core Animation Basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html), read 2026-12-21).
    A headless renderer can evaluate the same function at any time.
2. Animations as committed data.
    An animation is attached to a layer by key and then advanced without the app ([`add(_:forKey:)`](https://developer.apple.com/documentation/quartzcore/calayer/add(_:forkey:)), [Tech Talk 10857](https://developer.apple.com/videos/play/tech-talks/10857), read 2026-12-21).
    Inuit can let a slow build of the next tree never delay an animation that is already running.
3. The atomic commit.
    Layout, display and the packaging of the tree happen in one commit before anything is sent ([Tech Talk 10855](https://developer.apple.com/videos/play/tech-talks/10855), read 2026-12-21).
    Inuit's frame should be built as a whole and then swapped.
4. Bitmaps plus properties.
    Custom drawing is turned into an image and the compositor only places images ([Tech Talk 10855](https://developer.apple.com/videos/play/tech-talks/10855), read 2026-12-21).
    This is the same split as a flat list of draw records over a raster cache.
5. Rasterising a stable subtree.
    `shouldRasterize` caches a subtree as one bitmap and composites that ([`shouldRasterize`](https://developer.apple.com/documentation/quartzcore/calayer/shouldrasterize), read 2026-12-21).
    Inuit can keep a cached picture for a subtree that does not change.
6. Three named times per frame.
    Begin time, commit deadline and presentation time make late work visible as a commit hitch or a render hitch ([Understanding hitches in your app](https://developer.apple.com/documentation/xcode/understanding-hitches-in-your-app), read 2026-12-21).
    Inuit's headless clock can report the same three.

## What Inuit should avoid

1. A private render tree in another process.
    The render tree is "private to Core Animation" and lives in the render server ([Core Animation Basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html), [Understanding user interface responsiveness](https://developer.apple.com/documentation/xcode/understanding-user-interface-responsiveness), read 2026-12-21).
    Inuit must draw in one process, and in a guest with no other process.
2. Commit tied to a run loop.
    Implicit transactions commit "when the thread's runloop next iterates", and a program without a run loop must call `flush()` itself ([`CATransaction`](https://developer.apple.com/documentation/quartzcore/catransaction), [`flush()`](https://developer.apple.com/documentation/quartzcore/catransaction/flush()), read 2026-12-21).
    Inuit's commit should be an explicit call.
3. A bitmap for every layer.
    Core Animation "cach[es] the contents of views into bitmaps", and the guide notes that layers "do increase your app's memory overhead somewhat" ([Core Animation Basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html), read 2026-12-21).
    A guest with little memory should rasterise only what is visible.
4. Recursion over a deep tree at every commit.
    Packaging is recursive and "Expensive if layer tree is complex" ([Slides, page 29](https://devstreaming-cdn.apple.com/videos/wwdc/2014/419xxli6f60a6bs/419/419_advanced_graphics_and_animation_performance.pdf), read 2026-12-21).
    Inuit can walk its tree with an explicit stack and send a flat list.
5. The Objective-C and Swift runtime and the Apple frameworks. None of it is available to a `no_std` target.

## Not verified

- The name of the render server process on macOS. I found no Apple page that states it, and the study does not name it.
- The name of the render server process on iOS. A search result showed an Apple Developer Forums answer that calls `backboardd` "the render server on iOS", but the page redirected to a human verification page and I could not read it. Only visionOS is confirmed by a documentation page.
- How an ordinary layer's backing store reaches the render server. The pages read describe `IOSurface` and the legacy `CARemoteLayerClient` but do not say that `CALayer` contents are shared as IOSurfaces.
- That a window keeps moving or a scroll keeps scrolling on macOS or iOS while the owning app is stalled. The sources confirm that committed animations continue; they do not say this about window moves or scrolling.
- The WWDC14 session 419 transcript. Apple's page has no transcript; I read the slides only.
- The details of `isRemovedOnCompletion`, animation timing functions and `CAAnimationGroup`. Only their names were seen.

## Sources

All read on 2026-12-21.

- Core Animation Programming Guide, Core Animation Basics: https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html
- Quartz Core framework: https://developer.apple.com/documentation/quartzcore and the pages for `CALayer` (`presentation()`, `model()`, `add(_:forKey:)`, `contents`, `shouldRasterize`, `drawsAsynchronously`, `render(in:)`, `hitTest(_:)`, `layoutSublayers()`, `init(remoteClientId:)`), `CATransaction` (`commit()`, `flush()`), `CAAnimation`, `CAPropertyAnimation` (`isAdditive`), `CAMetalLayer`, `CATextLayer`, `CARenderer`, `CARemoteLayerClient`, `CARemoteLayerServer`
- IOSurface: https://developer.apple.com/documentation/iosurface
- Understanding user interface responsiveness: https://developer.apple.com/documentation/xcode/understanding-user-interface-responsiveness
- Understanding hitches in your app: https://developer.apple.com/documentation/xcode/understanding-hitches-in-your-app
- Improving app responsiveness: https://developer.apple.com/documentation/xcode/improving-app-responsiveness
- Understanding the visionOS render pipeline: https://developer.apple.com/documentation/visionos/understanding-the-visionos-render-pipeline
- WWDC23 session 10248, Analyze hangs with Instruments, transcript: https://developer.apple.com/videos/play/wwdc2023/10248/
- Tech Talk 10855, Explore UI animation hitches and the render loop, transcript: https://developer.apple.com/videos/play/tech-talks/10855
- Tech Talk 10856, Find and fix hitches in the commit phase, transcript: https://developer.apple.com/videos/play/tech-talks/10856
- Tech Talk 10857, Demystify and eliminate hitches in the render phase, transcript: https://developer.apple.com/videos/play/tech-talks/10857
- WWDC14 session 419, Advanced Graphics and Animations for iOS Apps, slides: https://devstreaming-cdn.apple.com/videos/wwdc/2014/419xxli6f60a6bs/419/419_advanced_graphics_and_animation_performance.pdf and the video page https://developer.apple.com/videos/play/wwdc2014/419/
- Apple Developer Forums thread 741156, seen only as a search excerpt: https://developer.apple.com/forums/thread/741156

