## ADDED Requirements

### Requirement: Linux: WebKit hands its frames over through shared memory

On Linux the app MUST set `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` before any thread and before GTK
(`force_webkit_shm_frames`), unless the user set it or `WEBKIT_DISABLE_DMABUF_RENDERER`: the DMA-BUF frames of
WebKitGTK paint nothing on some drivers (Fedora 45, X11, the proprietary NVIDIA driver), and the window stayed
transparent, or empty with the system title bar. WebKit keeps its GPU rendering; its web process inherits the variable.

#### Scenario: The user chose no renderer
- **WHEN** the app starts on Linux with neither variable set
- **THEN** WebKit hands its frames to the window through shared memory
- **AND** a variable the user set stays as it is (`WEBKIT_DMABUF_RENDERER_FORCE_SHM=0` keeps the DMA-BUF frames)
  [@test] src-tauri/src/main.rs (`webkit_draws_through_shared_memory_unless_the_user_chose_a_renderer`)
