use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
                texture::{TextureBuffer, TextureRenderElement},
                AsRenderElements,
            },
            ImportAll, ImportMem, Renderer, Texture,
        },
    },
    input::pointer::CursorImageStatus,
    render_elements,
    utils::{Clock, Monotonic, Physical, Point, Scale, Transform},
};
use std::{collections::BTreeMap, env::var, fs::File, io::Read, ops::Bound, time::Duration};
use xcursor::{parser::parse_xcursor, CursorTheme};

pub struct PointerElement<T: Texture> {
    default: BTreeMap<u64, TextureBuffer<T>>,
    total_delay: u64,
    current_delay: u64,
    status: CursorImageStatus,
}

impl<T: Texture> PointerElement<T> {
    pub fn new<R>(renderer: &mut R) -> Self
    where
        R: Renderer<TextureId = T> + ImportMem,
    {
        // Get cursor theme from environment or use default
        let theme = var("XCURSOR_THEME").ok().unwrap_or("default".into());

        // Get cursor size from environment or use 24
        let size = var("XCURSOR_SIZE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(24);

        // Load cursor theme
        let cursor_theme = CursorTheme::load(&theme);
        let cursor_path = cursor_theme.load_icon("default").unwrap();

        // Read cursor file
        let mut cursor_file = File::open(&cursor_path).unwrap();
        let mut cursor_data = vec![];
        cursor_file.read_to_end(&mut cursor_data).unwrap();

        // Parse cursor images and filter by size
        let cursor_images = parse_xcursor(&cursor_data)
            .unwrap()
            .into_iter()
            .filter(move |image| image.width == size as u32 && image.height == size as u32);

        let mut default = BTreeMap::new();
        let mut total_delay = 0;

        // Load each cursor frame as a texture
        for image in cursor_images {
            total_delay += image.delay as u64;

            // Import cursor image as texture
            let texture = renderer
                .import_memory(
                    image.pixels_rgba.as_slice(),
                    Fourcc::Abgr8888,
                    (size as i32, size as i32).into(),
                    false,
                )
                .unwrap();

            // Create texture buffer from texture
            let texture_buffer =
                TextureBuffer::from_texture(renderer, texture, 1, Transform::Normal, None);

            // Store with cumulative delay for animation
            default.insert(total_delay, texture_buffer);
        }

        Self {
            default,
            total_delay,
            current_delay: 0,
            status: smithay::input::pointer::CursorImageStatus::default_named(),
        }
    }

    /// Update current animation frame based on clock
    pub fn set_current_delay(&mut self, clock: &Clock<Monotonic>) {
        let current_duration = Duration::from(clock.now());
        self.current_delay = self.total_delay % current_duration.as_millis() as u64;
    }

    /// Set cursor status (hidden, default, or custom surface)
    pub fn set_status(&mut self, status: CursorImageStatus) {
        self.status = status;
    }
}

// Define render element type for pointer
render_elements! {
    pub PointerRenderElement<R> where
        R: ImportAll + Renderer;
    Surface=WaylandSurfaceRenderElement<R>,
    Texture=TextureRenderElement<R::TextureId>,
}

// Implement rendering for pointer element
impl<T: Texture + Clone + 'static, R> AsRenderElements<R> for PointerElement<T>
where
    R: Renderer<TextureId = T> + ImportAll,
{
    type RenderElement = PointerRenderElement<R>;

    fn render_elements<E>(
        &self,
        renderer: &mut R,
        location: Point<i32, Physical>,
        scale: Scale<f64>,
        alpha: f32,
    ) -> Vec<E>
    where
        E: From<PointerRenderElement<R>>,
    {
        match &self.status {
            CursorImageStatus::Hidden => vec![], // Don't render if hidden
            CursorImageStatus::Named(_) => {
                // Find current animation frame for named cursor
                let texture = self
                    .default
                    .range((Bound::Included(self.current_delay), Bound::Unbounded))
                    .next()
                    .unwrap();

                // Create render element from texture
                let element =
                    PointerRenderElement::<R>::from(TextureRenderElement::from_texture_buffer(
                        location.to_f64(),
                        texture.1,
                        None,
                        None,
                        None,
                        smithay::backend::renderer::element::Kind::Cursor,
                    ))
                    .into();

                vec![element]
            }
            _ if !matches!(self.status, smithay::input::pointer::CursorImageStatus::Hidden | smithay::input::pointer::CursorImageStatus::Surface(_)) => {
                // Find current animation frame
                let texture = self
                    .default
                    .range((Bound::Included(self.current_delay), Bound::Unbounded))
                    .next()
                    .unwrap();

                // Create render element from texture
                let element =
                    PointerRenderElement::<R>::from(TextureRenderElement::from_texture_buffer(
                        location.to_f64(),
                        texture.1,
                        None,
                        None,
                        None,
                        smithay::backend::renderer::element::Kind::Cursor,
                    ))
                    .into();

                vec![element]
            }
            CursorImageStatus::Surface(surface) => {
                // Render custom cursor surface from client
                render_elements_from_surface_tree(
                    renderer,
                    surface,
                    location,
                    scale,
                    alpha,
                    smithay::backend::renderer::element::Kind::Unspecified,
                )
                    .into_iter()
                    .map(E::from)
                    .collect()
            }
        }
    }
}

