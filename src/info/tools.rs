//! Cas's ready-made tools, by the type they're used on, for an editor's suggestions after a
//! `.`: `scores.` offers the array tools, `Maths.` the maths tools. `T` stands for the type of
//! an array's or grid's items, and `V` for the vector's own type.

/// One ready-made tool: the type it's used on, its name, how it's written and what it does.
pub struct Tool {
    pub on: &'static str,
    pub name: &'static str,
    pub signature: &'static str,
    pub help: &'static str,
    /// Used on a tool box by its name (`Maths.sqrt`), rather than on a value.
    pub boxed: bool,
}

const fn tool(
    on: &'static str,
    name: &'static str,
    signature: &'static str,
    help: &'static str,
) -> Tool {
    Tool {
        on,
        name,
        signature,
        help,
        boxed: false,
    }
}

/// A tool used on a tool box by its name: `Maths.sqrt(16)`, `Vector3.up`.
const fn boxed(
    on: &'static str,
    name: &'static str,
    signature: &'static str,
    help: &'static str,
) -> Tool {
    Tool {
        on,
        name,
        signature,
        help,
        boxed: true,
    }
}

/// Every tool, grouped by what it's used on: `int`, `float`, `string`, `Array`, `Grid`,
/// `Vector2`, `Vector3`, `Rotation`, `Colour`, `Timer`, `Cooldown`, `Task`, `Tween`, `Spring`,
/// a game's own `Random`, and the tool boxes `Maths`, `Random`, `Save`, `Json`, `Vector2`, `Vector3`,
/// `Rotation`, `Grid`, `Colour` and `Ease` (used by name, as in `Maths.sqrt(16)`; those have
/// `"box": true` in the JSON).
#[rustfmt::skip]
pub const TOOLS: &[Tool] = &[
    // Numbers.
    tool("int", "decimals", "method string decimals(int count)", "the number as text with that many decimals: \"3.00\""),
    tool("int", "padded", "method string padded(int width)", "the number as text, filled with zeros in front: \"007\""),
    tool("float", "round", "method int round()", "the nearest whole number"),
    tool("float", "floor", "method int floor()", "the whole number below"),
    tool("float", "ceil", "method int ceil()", "the whole number above"),
    tool("float", "decimals", "method string decimals(int count)", "the number as text with that many decimals: \"3.14\""),
    // Text.
    tool("string", "count", "method int count()", "how many letters"),
    tool("string", "upper", "method string upper()", "in capitals"),
    tool("string", "lower", "method string lower()", "in small letters"),
    tool("string", "contains", "method bool contains(string part)", "whether that text is in it"),
    tool("string", "split", "method Array(string) split(string between)", "the pieces between each split"),
    tool("string", "trim", "method string trim()", "without spaces at either end"),
    tool("string", "int", "method int int()", "the text read as a whole number, or nothing"),
    tool("string", "float", "method float float()", "the text read as a number, or nothing"),
    // Arrays.
    tool("Array", "add", "method add(T value)", "adds to the end, with the next whole-number key"),
    tool("Array", "remove", "method remove(key k) or remove(T value)", "removes the item with that key (key:) or the first that is that value (value:)"),
    tool("Array", "has", "method bool has(key k) or has(T value)", "whether there's that key (key:) or that value (value:)"),
    tool("Array", "get", "method T get(key k, T fallback: nothing)", "the item with that key, or the fallback (nothing when left out) when there's none"),
    tool("Array", "count", "method int count(method bool(T item) rule)", "how many items (with a rule: how many it says yes to)"),
    tool("Array", "clear", "method clear()", "removes every item"),
    tool("Array", "find", "method Array(T) find(method bool(T item) rule)", "a new list of the items the rule says yes to"),
    tool("Array", "first", "method T first(method bool(T item) rule)", "the first item (with a rule: the first it says yes to), or nothing"),
    tool("Array", "last", "method T last()", "the last item, or nothing"),
    tool("Array", "any", "method bool any(method bool(T item) rule)", "whether any item gets a yes"),
    tool("Array", "all", "method bool all(method bool(T item) rule)", "whether every item gets a yes"),
    tool("Array", "sort", "method Array(T) sort()", "a new list from smallest to largest, or alphabetically"),
    tool("Array", "sortBy", "method Array(T) sortBy(method bool(T a, T b) rule)", "a new list, a before b whenever the rule says yes"),
    tool("Array", "sum", "method T sum()", "the numbers added up"),
    tool("Array", "min", "method T min()", "the smallest"),
    tool("Array", "max", "method T max()", "the largest"),
    tool("Array", "shuffle", "method Array(T) shuffle(Random dice: nothing)", "a new list in a random order (from a generator of your own, when given one)"),
    // Grids.
    tool("Grid", "width", "method int width()", "how many squares across"),
    tool("Grid", "height", "method int height()", "how many squares down"),
    tool("Grid", "get", "method T get(int x, int y, T fallback: nothing)", "the square at that place, or the fallback (nothing when left out) when it's outside the grid"),
    // Vectors.
    tool("Vector2", "x", "float x", "the first part"),
    tool("Vector2", "y", "float y", "the second part"),
    tool("Vector3", "x", "float x", "the first part"),
    tool("Vector3", "y", "float y", "the second part"),
    tool("Vector3", "z", "float z", "the third part"),
    tool("Vector2", "length", "method float length()", "how long it is"),
    tool("Vector2", "normalized", "method V normalized()", "the same direction, length 1"),
    tool("Vector2", "distanceTo", "method float distanceTo(V other)", "how far apart two places are"),
    tool("Vector2", "dot", "method float dot(V other)", "how alike two directions are"),
    tool("Vector2", "lerp", "method V lerp(V target, float t)", "a place between: halfway when t is 0.5"),
    tool("Vector2", "moveTowards", "method V moveTowards(V target, float step)", "moved towards target by at most step"),
    tool("Vector2", "angleTo", "method float angleTo(V other)", "the angle between two directions, in degrees"),
    tool("Vector3", "length", "method float length()", "how long it is"),
    tool("Vector3", "normalized", "method V normalized()", "the same direction, length 1"),
    tool("Vector3", "distanceTo", "method float distanceTo(V other)", "how far apart two places are"),
    tool("Vector3", "dot", "method float dot(V other)", "how alike two directions are"),
    tool("Vector3", "cross", "method Vector3 cross(Vector3 other)", "the direction at right angles to both"),
    tool("Vector3", "lerp", "method V lerp(V target, float t)", "a place between: halfway when t is 0.5"),
    tool("Vector3", "moveTowards", "method V moveTowards(V target, float step)", "moved towards target by at most step"),
    tool("Vector3", "angleTo", "method float angleTo(V other)", "the angle between two directions, in degrees"),
    tool("Vector2", "reflect", "method V reflect(V normal)", "the direction bounced off a surface facing normal"),
    tool("Vector3", "reflect", "method V reflect(V normal)", "the direction bounced off a surface facing normal"),
    tool("Vector2", "rotated", "method Vector2 rotated(float degrees)", "turned by that many degrees, from x towards y"),
    tool("Vector2", "perpendicular", "method Vector2 perpendicular()", "the direction at right angles, turned a quarter from x towards y"),
    // Rotations.
    tool("Rotation", "forward", "method Vector3 forward()", "the direction it faces"),
    // Colours.
    tool("Colour", "r", "float r", "how red, from 0 to 1"),
    tool("Colour", "g", "float g", "how green, from 0 to 1"),
    tool("Colour", "b", "float b", "how blue, from 0 to 1"),
    tool("Colour", "a", "float a", "how solid, from 0 (see-through) to 1"),
    tool("Colour", "lerp", "method Colour lerp(Colour other, float t)", "a colour between: halfway when t is 0.5"),
    tool("Colour", "withAlpha", "method Colour withAlpha(float a)", "the same colour, as see-through as a says"),
    // Timers, cooldowns and tasks.
    tool("Timer", "stop", "method stop()", "stops it"),
    tool("Timer", "left", "method float left()", "seconds until it next runs"),
    tool("Cooldown", "ready", "method bool ready()", "whether it's ready"),
    tool("Cooldown", "start", "method start()", "starts the wait again"),
    tool("Cooldown", "left", "method float left()", "seconds left"),
    tool("Task", "stop", "method stop()", "stops it where it is"),
    tool("Tween", "stop", "method stop()", "stops it, leaving the value where it's got to"),
    tool("Tween", "done", "method bool done()", "whether it's no longer sliding"),
    tool("Spring", "follow", "method T follow(T now, T target, float delta)", "now moved smoothly towards target, for a number or a vector"),
    tool("Spring", "reset", "method reset()", "stops it where it is, with no speed left"),
    // A game's own generator, `Random dice: 42;`.
    tool("Random", "int", "method int int(int low, int high)", "a whole number from low to high"),
    tool("Random", "float", "method float float()", "a number from 0 up to 1"),
    tool("Random", "range", "method float range(float low, float high)", "a number from low up to high"),
    tool("Random", "chance", "method bool chance(float chance)", "true that often: 0.25 is one time in four"),
    tool("Random", "pick", "method T pick(Array(T) items)", "one item from an array"),
    tool("Random", "weighted", "method key weighted(Array(float) weights)", "one key, each as likely as its number says"),
    tool("Random", "direction", "method Vector3 direction()", "a direction, length 1"),
    tool("Random", "insideCircle", "method Vector2 insideCircle()", "a place within a circle of radius 1"),
    tool("Random", "insideSphere", "method Vector3 insideSphere()", "a place within a ball of radius 1"),
    // Tool boxes, used by their names.
    boxed("Maths", "sqrt", "method float sqrt(float x)", "the square root"),
    boxed("Maths", "pow", "method float pow(float x, float power)", "a power: Maths.pow(2, 3) is 8"),
    boxed("Maths", "abs", "method float abs(float x)", "without its sign"),
    boxed("Maths", "sign", "method int sign(float x)", "which way: -1, 0 or 1"),
    boxed("Maths", "min", "method float min(float a, float b)", "the smaller"),
    boxed("Maths", "max", "method float max(float a, float b)", "the larger"),
    boxed("Maths", "clamp", "method float clamp(float x, float low, float high)", "x kept between low and high"),
    boxed("Maths", "lerp", "method float lerp(float a, float b, float t)", "a value between a and b: halfway when t is 0.5"),
    boxed("Maths", "inverseLerp", "method float inverseLerp(float a, float b, float x)", "how far x is from a to b"),
    boxed("Maths", "remap", "method float remap(float x, float fromLow, float fromHigh, float toLow, float toHigh)", "x moved from one range to another"),
    boxed("Maths", "moveTowards", "method float moveTowards(float now, float target, float step)", "now moved towards target by at most step"),
    boxed("Maths", "wrap", "method int wrap(int i, int count)", "i counted round in a circle from 0 to count - 1"),
    boxed("Maths", "sin", "method float sin(float degrees)", "the sine of an angle in degrees"),
    boxed("Maths", "cos", "method float cos(float degrees)", "the cosine of an angle in degrees"),
    boxed("Maths", "atan2", "method float atan2(float y, float x)", "the angle of a direction, in degrees"),
    boxed("Maths", "smoothStep", "method float smoothStep(float a, float b, float x)", "0 at a, 1 at b, a smooth climb between"),
    boxed("Maths", "deltaAngle", "method float deltaAngle(float a, float b)", "the shortest turn from a to b, in degrees, from -180 to 180"),
    boxed("Maths", "moveTowardsAngle", "method float moveTowardsAngle(float now, float target, float step)", "now turned towards target the short way, by at most step"),
    boxed("Maths", "lerpAngle", "method float lerpAngle(float a, float b, float t)", "an angle between a and b, the short way round"),
    boxed("Maths", "bezier", "method T bezier(T start, T bend, T end, float t)", "a point along a curve, for numbers or vectors (a second bend can go after the first)"),
    boxed("Maths", "noise", "method float noise(float x, float y, float z)", "smooth noise from -1 to 1, along a line, a plane or a space (y and z can be left out)"),
    boxed("Maths", "pi", "float pi", "3.14159…"),
    boxed("Random", "int", "method int int(int low, int high)", "a whole number from low to high"),
    boxed("Random", "float", "method float float()", "a number from 0 up to 1"),
    boxed("Random", "chance", "method bool chance(float chance)", "true that often: 0.25 is one time in four"),
    boxed("Random", "pick", "method T pick(Array(T) items)", "one item from an array"),
    boxed("Random", "weighted", "method key weighted(Array(float) weights)", "one key, each as likely as its number says"),
    boxed("Random", "direction", "method Vector3 direction()", "a direction, length 1"),
    boxed("Random", "range", "method float range(float low, float high)", "a number from low up to high"),
    boxed("Random", "insideCircle", "method Vector2 insideCircle()", "a place within a circle of radius 1"),
    boxed("Random", "insideSphere", "method Vector3 insideSphere()", "a place within a ball of radius 1"),
    boxed("Random", "seed", "method seed(int seed)", "makes the random numbers from here on repeat"),
    boxed("Save", "write", "method write(string name, T value)", "keeps a value under that name"),
    boxed("Save", "read", "method T read(string name)", "the value kept under that name, or nothing"),
    boxed("Save", "has", "method bool has(string name)", "whether there's a save of that name"),
    boxed("Save", "delete", "method delete(string name)", "removes that save"),
    boxed("Json", "write", "method string write(T value)", "the value as JSON text, for data files, settings, mods and the web"),
    boxed("Json", "read", "method T read(string text)", "the JSON text read as the type of the place it goes, or nothing (with a warning) when it doesn't fit; `Json.read(text, Game);` puts it into a module already made"),
    boxed("Vector3", "up", "Vector3 up", "the direction up, length 1"),
    boxed("Vector3", "forward", "Vector3 forward", "the direction forward, length 1"),
    boxed("Vector3", "right", "Vector3 right", "the direction right, length 1"),
    boxed("Vector3", "down", "Vector3 down", "the direction down, length 1"),
    boxed("Vector3", "left", "Vector3 left", "the direction left, length 1"),
    boxed("Vector3", "back", "Vector3 back", "the direction back, length 1"),
    boxed("Vector2", "up", "Vector2 up", "the direction up, [0, 1]"),
    boxed("Vector2", "down", "Vector2 down", "the direction down, [0, -1]"),
    boxed("Vector2", "left", "Vector2 left", "the direction left, [-1, 0]"),
    boxed("Vector2", "right", "Vector2 right", "the direction right, [1, 0]"),
    boxed("Colour", "fromHSV", "method Colour fromHSV(float hue, float strength, float brightness)", "a colour from its hue in degrees (0 red, 120 green, 240 blue), strength and brightness"),
    boxed("Rotation", "lookAt", "method Rotation lookAt(Vector3 from, Vector3 target)", "the turn needed to face target"),
    boxed("Grid", "filled", "method Grid(T) filled(int width, int height, T value)", "a grid with every square that value"),
    boxed("Ease", "Linear", "Ease Linear", "even speed (the default); as a tool, Ease.Linear(t) gives how far along at t of the way through"),
    boxed("Ease", "In", "Ease In", "starts slow; as a tool, Ease.In(t) gives how far along at t of the way through"),
    boxed("Ease", "Out", "Ease Out", "ends slow; as a tool, Ease.Out(t) gives how far along at t of the way through"),
    boxed("Ease", "InOut", "Ease InOut", "starts and ends slow; as a tool, Ease.InOut(t) gives how far along at t of the way through"),
    boxed("Ease", "Bounce", "Ease Bounce", "bounces at the end; as a tool, Ease.Bounce(t) gives how far along at t of the way through"),
    boxed("Ease", "Elastic", "Ease Elastic", "springs past and back; as a tool, Ease.Elastic(t) gives how far along at t of the way through"),
    boxed("Ease", "Back", "Ease Back", "overshoots a little, then settles; as a tool, Ease.Back(t) gives how far along at t of the way through"),
];

/// Whether a tool is used on a tool box by its name (`Maths.sqrt`), rather than on a value.
pub fn on_a_box(t: &Tool) -> bool {
    t.boxed
}
