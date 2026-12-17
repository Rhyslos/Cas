---------------------------------------------------------------------------------------------
-- Game maths: vectors, rotations, colours, Maths and Random.
--
-- Vectors, rotations and colours are values, like numbers: none is ever changed once made.
-- `at.y: 0;` makes a new vector with that part changed, and gives it to `at`.

local vector2_meta = { __cas = "Vector2", word = "Vector2" }
local vector3_meta = { __cas = "Vector3", word = "Vector3" }
local rotation_meta = { __cas = "Rotation", word = "Rotation" }
local colour_meta = { __cas = "Colour", word = "Colour" }

@native function V.v2(x: number, y: number)
	return setmetatable({ x = x, y = y }, vector2_meta)
end

@native function V.v3(x: number, y: number, z: number)
	return setmetatable({ x = x, y = y, z = z }, vector3_meta)
end

local function is3(v): boolean
	return getmetatable(v) == vector3_meta
end

local function make(like, x: number, y: number, z: number?)
	if is3(like) then
		return V.v3(x, y, z :: number)
	end
	return V.v2(x, y)
end

-- A vector can hold nothing in a part (`at.y: maybe;`), and maths on it can't be done (0.32):
-- each tool below first looks for such a part, and stops with a message naming it, and the
-- vector as the program wrote it (`name`, which the program hands over), or "this vector" when
-- the runtime itself is the one using it. `doing` says what can't be done, with `{}` for the
-- vector: "{} can't be added to".
local function first_missing(v): string?
	if v.x == nil then
		return "x"
	elseif v.y == nil then
		return "y"
	elseif v.z == nil and getmetatable(v) == vector3_meta then
		return "z"
	end
	return nil
end

local function missing(v, name: string?, doing: string)
	local part = first_missing(v)
	if part == nil then
		return
	end
	local said = string.gsub(doing, "{}", function()
		return name or "it"
	end)
	if name == nil then
		stop("This vector's " .. part .. " is nothing, so " .. said .. ". Give its " .. part .. " a number first.")
	end
	-- A name that can be given a value shows how: `at.y: 0;`.
	local fix = if string.match(name, "^[%a_][%w_]*[%w_.]*$") then ": `" .. name .. "." .. part .. ": 0;`." else "."
	stop(name .. "'s " .. part .. " is nothing, so " .. said .. ". Give " .. part .. " a number first" .. fix)
end
V.vector_missing = missing

-- The sums below make their vector in place, without `make`: they're in nearly every line
-- that moves something, so each call saved counts.
function V.vadd(a, b, na: string?, nb: string?)
	missing(a, na, "{} can't be added to")
	missing(b, nb, "{} can't be added")
	if getmetatable(a) == vector3_meta then
		return setmetatable({ x = a.x + b.x, y = a.y + b.y, z = a.z + b.z }, vector3_meta)
	end
	return setmetatable({ x = a.x + b.x, y = a.y + b.y }, vector2_meta)
end

function V.vsub(a, b, na: string?, nb: string?)
	missing(a, na, "{} can't have anything taken from it")
	missing(b, nb, "{} can't be taken away")
	if getmetatable(a) == vector3_meta then
		return setmetatable({ x = a.x - b.x, y = a.y - b.y, z = a.z - b.z }, vector3_meta)
	end
	return setmetatable({ x = a.x - b.x, y = a.y - b.y }, vector2_meta)
end

function V.vmul(v, n: number, name: string?)
	missing(v, name, "{} can't be multiplied")
	if getmetatable(v) == vector3_meta then
		return setmetatable({ x = v.x * n, y = v.y * n, z = v.z * n }, vector3_meta)
	end
	return setmetatable({ x = v.x * n, y = v.y * n }, vector2_meta)
end

function V.vdiv(v, n: number, message: string, name: string?)
	if n == 0 then
		stop(message)
	end
	missing(v, name, "{} can't be divided")
	return V.vmul(v, 1 / n)
end

function V.vneg(v, name: string?)
	missing(v, name, "{} can't be made negative")
	return V.vmul(v, -1)
end

-- `a + b * n` and `a - b * n`, the general way.
function V.vaddmul(a, b, n: number, na: string?, nb: string?)
	-- `b * n` first, as `a + b * n` is worked out.
	missing(b, nb, "{} can't be multiplied")
	missing(a, na, "{} can't be added to")
	return V.vadd(a, V.vmul(b, n))
end

function V.vsubmul(a, b, n: number, na: string?, nb: string?)
	-- `b * n` first, as `a + b * n` is worked out.
	missing(b, nb, "{} can't be multiplied")
	missing(a, na, "{} can't have anything taken from it")
	return V.vsub(a, V.vmul(b, n))
end

-- at.y: 0; gives a new vector with part `part` changed. The writer has made sure `v` isn't
-- nothing.
function V.with(v, part: string, value: number)
	local x, y, z = v.x, v.y, v.z
	if part == "x" then
		x = value
	elseif part == "y" then
		y = value
	else
		z = value
	end
	return make(v, x, y, z)
end

function V.dot(a, b, na: string?, nb: string?): number
	missing(a, na, "the dot product can't be worked out")
	missing(b, nb, "the dot product can't be worked out")
	return a.x * b.x + a.y * b.y + (if is3(a) then a.z * b.z else 0)
end

function V.length(v, name: string?): number
	missing(v, name, "{}'s length can't be found")
	return math.sqrt(V.dot(v, v))
end

-- The same direction, length 1. A vector of length 0 has no direction, and stays as it is.
function V.normalized(v, name: string?)
	missing(v, name, "{} can't be made length 1")
	local length = V.length(v)
	if length == 0 then
		return v
	end
	return V.vmul(v, 1 / length)
end

function V.distance(a, b, na: string?, nb: string?): number
	missing(a, na, "the distance can't be measured")
	missing(b, nb, "the distance can't be measured")
	return V.length(V.vsub(a, b))
end

function V.cross(a, b, na: string?, nb: string?)
	missing(a, na, "the cross product can't be worked out")
	missing(b, nb, "the cross product can't be worked out")
	return V.v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
end

function V.vlerp(a, b, t: number, na: string?, nb: string?)
	missing(a, na, "{} can't be blended")
	missing(b, nb, "{} can't be blended")
	return V.vadd(a, V.vmul(V.vsub(b, a), t))
end

-- `at` moved towards `target` by at most `step`, never past it.
function V.vmove(at, target, step: number, na: string?, nb: string?)
	missing(at, na, "{} can't be moved")
	missing(target, nb, "{} can't be moved towards")
	local gap = V.vsub(target, at)
	local length = V.length(gap)
	if length <= step or length == 0 then
		return target
	end
	return V.vadd(at, V.vmul(gap, step / length))
end

-- A Vector2 turned by `degrees`, the way from x towards y.
function V.rotated(v, degrees: number, name: string?)
	missing(v, name, "{} can't be turned")
	local c, s = V.cos(degrees), V.sin(degrees)
	return V.v2(v.x * c - v.y * s + 0, v.x * s + v.y * c + 0)
end

-- A Vector2 at right angles: turned a quarter, the way from x towards y.
function V.perpendicular(v, name: string?)
	missing(v, name, "{} can't be turned")
	return V.v2(-v.y + 0, v.x + 0)
end

-- A direction bounced off a surface facing `normal`, as a ball off a wall. The normal is made
-- length 1 first; one of length 0 faces nowhere, and the direction stays as it is.
function V.reflect(v, normal, na: string?, nb: string?)
	missing(normal, nb, "{} can't be bounced off")
	local n = V.normalized(normal)
	if V.length(n) == 0 then
		return v
	end
	missing(v, na, "{} can't be bounced")
	return V.vsub(v, V.vmul(n, 2 * V.dot(v, n)))
end

-- The angle between two directions, in degrees: 0 when either has no length.
function V.angle(a, b, na: string?, nb: string?): number
	missing(a, na, "the angle can't be measured")
	missing(b, nb, "the angle can't be measured")
	local lengths = V.length(a) * V.length(b)
	if lengths == 0 then
		return 0
	end
	return math.deg(math.acos(math.clamp(V.dot(a, b) / lengths, -1, 1)))
end

---------------------------------------------------------------------------------------------
-- Rotations, written in degrees around x, y and z, and turned in the order z, x, then y, as
-- game engines usually do. Each also keeps itself as a quaternion, the safer form that never
-- gets stuck, for the engine and for sliding between rotations later.

function V.rot(x: number, y: number, z: number)
	local hx, hy, hz = math.rad(x) / 2, math.rad(y) / 2, math.rad(z) / 2
	local cx, sx = math.cos(hx), math.sin(hx)
	local cy, sy = math.cos(hy), math.sin(hy)
	local cz, sz = math.cos(hz), math.sin(hz)
	-- y, then x, then z, read from the outside in: z is turned first.
	return setmetatable({
		x = x,
		y = y,
		z = z,
		qw = cy * cx * cz + sy * sx * sz,
		qx = cy * sx * cz + sy * cx * sz,
		qy = sy * cx * cz - cy * sx * sz,
		qz = cy * cx * sz - sy * sx * cz,
	}, rotation_meta)
end

-- The rotation a quaternion turns by, in degrees (z, then x, then y, as V.rot makes them).
local function from_quaternion(w: number, x: number, y: number, z: number)
	local m12 = 2 * (y * z - w * x)
	local pitch, yaw, roll
	if math.abs(m12) < 0.9999999 then
		pitch = math.asin(-m12)
		yaw = math.atan2(2 * (x * z + w * y), 1 - 2 * (x * x + y * y))
		roll = math.atan2(2 * (x * y + w * z), 1 - 2 * (x * x + z * z))
	else
		pitch = math.asin(math.clamp(-m12, -1, 1))
		yaw = math.atan2(-2 * (x * z - w * y), 1 - 2 * (y * y + z * z))
		roll = 0
	end
	-- Tidy away a hair's breadth of difference from whole degrees, and never show -0.
	local function tidy(r: number): number
		local d = math.deg(r)
		local whole = math.round(d)
		if math.abs(d - whole) < 1e-9 then
			d = whole
		end
		return d + 0
	end
	return V.rot(tidy(pitch), tidy(yaw), tidy(roll))
end

-- The quaternion `along` of the way from `a` to `b` (0 to 1), turning the short way round.
local function slide_quaternion(a, b, along: number): (number, number, number, number)
	local aw, ax, ay, az = a.qw, a.qx, a.qy, a.qz
	local bw, bx, by, bz = b.qw, b.qx, b.qy, b.qz
	local d = aw * bw + ax * bx + ay * by + az * bz
	if d < 0 then
		-- The same turn, written the other way: going to it is the shorter way round.
		bw, bx, by, bz, d = -bw, -bx, -by, -bz, -d
	end
	local s, t
	if d > 0.9995 then
		s, t = 1 - along, along
	else
		local angle = math.acos(math.clamp(d, -1, 1))
		local sin = math.sin(angle)
		s, t = math.sin((1 - along) * angle) / sin, math.sin(along * angle) / sin
	end
	local w, x, y, z = s * aw + t * bw, s * ax + t * bx, s * ay + t * by, s * az + t * bz
	local length = math.sqrt(w * w + x * x + y * y + z * z)
	return w / length, x / length, y / length, z / length
end

-- A rotation `along` of the way from `a` to `b` (0 to 1), turning the short way round.
function V.rot_between(a, b, along: number)
	return from_quaternion(slide_quaternion(a, b, along))
end

-- The same, kept as a quaternion (0.38's `lerp` and `rotateTowards`): its degrees are worked out
-- only if they're read, so turning towards something every frame costs no sines.
function V.rot_slide(a, b, along: number)
	return V.rot_q(slide_quaternion(a, b, along))
end

-- The direction a rotation faces: forward ([0, 0, 1]) turned by it.
function V.forward(r)
	local cx, sx, cy, sy = V.cos(r.x), V.sin(r.x), V.cos(r.y), V.sin(r.y)
	return V.v3(cx * sy, -sx + 0, cx * cy)
end

-- The rotation that faces from `from` towards `to`, with no roll.
function V.look_at(from, to, na: string?, nb: string?)
	missing(from, na, "Rotation.lookAt can't look from {}")
	missing(to, nb, "Rotation.lookAt can't look at {}")
	local d = V.vsub(to, from)
	local length = V.length(d)
	if length == 0 then
		return V.rot(0, 0, 0)
	end
	local pitch = -math.deg(math.asin(math.clamp(d.y / length, -1, 1)))
	local yaw = math.deg(math.atan2(d.x, d.z))
	return V.rot(pitch + 0, yaw + 0, 0)
end

-- Two rotations are the same when they turn things the same way.
local function same_rotation(a, b): boolean
	local d = a.qw * b.qw + a.qx * b.qx + a.qy * b.qy + a.qz * b.qz
	return math.abs(math.abs(d) - 1) < 1e-9
end

---------------------------------------------------------------------------------------------
-- Colours: red, green, blue and how see-through, each from 0 to 1.

function V.colour(r: number, g: number, b: number, a: number?)
	local alpha = if a == nil then 1 else a
	for _, part in { r, g, b, alpha } do
		if part < 0 or part > 1 then
			stop(
				"A colour's numbers go from 0 to 1, and one of them is "
					.. V.float_text(part)
					.. ". Keep each between 0 and 1, like `[1, 0.5, 0]`; `Maths.clamp(x, 0, 1)` helps."
			)
		end
	end
	return setmetatable({ r = r, g = g, b = b, a = alpha }, colour_meta)
end

-- A colour from its web code: "#87ceeb", or "#87ceeb80" with how see-through.
function V.hex(code: string, where: string)
	local digits = string.match(code, "^#(%x+)$")
	if digits == nil or (#digits ~= 6 and #digits ~= 8) then
		stop(
			where
				.. " is \""
				.. code
				.. "\", which isn't a colour's web code. A web code is `#` and six letters from 0 to 9 and a to f, like \"#87ceeb\", with two more for how see-through."
		)
	end
	local function part(i: number): number
		return (tonumber(string.sub(digits, i, i + 1), 16) :: number) / 255
	end
	return V.colour(part(1), part(3), part(5), if #digits == 8 then part(7) else 1)
end

-- `a.lerp(b, t)` for colours: a colour between two, each number kept from 0 to 1.
function V.colour_lerp(a, b, t: number)
	local function part(x: number, y: number): number
		return math.clamp(x + (y - x) * t, 0, 1)
	end
	return V.colour(part(a.r, b.r), part(a.g, b.g), part(a.b, b.b), part(a.a, b.a))
end

-- `c.withAlpha(0.5)`: the same colour, as see-through as `alpha` says.
function V.with_alpha(c, alpha: number)
	if alpha < 0 or alpha > 1 then
		stop(
			"withAlpha() gives a colour how see-through it is, from 0 (not at all there) to 1 (solid), and it got "
				.. V.float_text(alpha)
				.. ". Keep it between 0 and 1, like `.withAlpha(0.5)`."
		)
	end
	return V.colour(c.r, c.g, c.b, alpha)
end

-- Colour.fromHSV(h, s, v): a colour from its hue (an angle round the colour wheel, in degrees:
-- 0 red, 120 green, 240 blue), how strong it is, and how bright, each of those from 0 to 1.
function V.from_hsv(h: number, s: number, v: number)
	for _, pair in { { "strength", s }, { "brightness", v } } do
		local n = pair[2]
		if n < 0 or n > 1 then
			stop(
				"Colour.fromHSV takes a hue in degrees, then a strength and a brightness from 0 to 1, and its "
					.. pair[1]
					.. " is "
					.. V.float_text(n)
					.. ". Keep it between 0 and 1, like `Colour.fromHSV(120, 1, 0.5)`."
			)
		end
	end
	local hue = (h % 360) / 60
	local c = v * s
	local x = c * (1 - math.abs(hue % 2 - 1))
	local r, g, b
	if hue < 1 then
		r, g, b = c, x, 0
	elseif hue < 2 then
		r, g, b = x, c, 0
	elseif hue < 3 then
		r, g, b = 0, c, x
	elseif hue < 4 then
		r, g, b = 0, x, c
	elseif hue < 5 then
		r, g, b = x, 0, c
	else
		r, g, b = c, 0, x
	end
	local m = v - c
	local function tidy(n: number): number
		return math.clamp(n + m, 0, 1)
	end
	return V.colour(tidy(r), tidy(g), tidy(b))
end

---------------------------------------------------------------------------------------------
-- Maths, with angles in degrees.

function V.sqrt(x: number, message: string): number
	if x < 0 then
		stop(message)
	end
	return math.sqrt(x)
end

-- A whole number to a whole power.
function V.ipow(a: number, b: number): number
	if b < 0 then
		stop(
			"Maths.pow with two ints gives an int, and a power below 0 ("
				.. V.int_text(b)
				.. ") would give a fraction. Use a float: `Maths.pow(2.0, -1)`."
		)
	end
	return V.whole(a ^ b)
end

function V.fpow(a: number, b: number): number
	local result = a ^ b
	if result ~= result or result == math.huge or result == -math.huge then
		stop(
			"Maths.pow("
				.. V.float_text(a)
				.. ", "
				.. V.float_text(b)
				.. ") has no answer as a number. Check the numbers first: a power of a number below 0 needs a whole power."
		)
	end
	return result
end

function V.clamp(x: number, low: number, high: number): number
	if low > high then
		stop(
			"Maths.clamp keeps a value between a low and a high, and its low ("
				.. V.text(tostring(low))
				.. ") is above its high ("
				.. V.text(tostring(high))
				.. "). Give the lower one first: `Maths.clamp(x, 0, 10)`."
		)
	end
	return math.clamp(x, low, high)
end

function V.lerp(a: number, b: number, t: number): number
	return a + (b - a) * t
end

-- Maths.inverseLerp(a, b, x): how far `x` is from `a` to `b`, 0 at `a` and 1 at `b`, the
-- other way round from lerp. Not kept between 0 and 1: a value past `b` gives more than 1.
function V.inverse_lerp(a: number, b: number, x: number): number
	if a == b then
		stop(
			"Maths.inverseLerp says how far a value is from one end to the other, and both ends are "
				.. V.float_text(a)
				.. ", so there's no way from one to the other. Give it two different ends, like `Maths.inverseLerp(0, 100, hp)`."
		)
	end
	return (x - a) / (b - a)
end

-- Maths.remap(x, fromLow, fromHigh, toLow, toHigh): `x` moved from one range to another, so
-- it's as far along the second as it was along the first.
function V.remap(x: number, from_low: number, from_high: number, to_low: number, to_high: number): number
	if from_low == from_high then
		stop(
			"Maths.remap moves a value from one range to another, and the first range's ends are both "
				.. V.float_text(from_low)
				.. ", so there's no way along it. Give it two different ends, like `Maths.remap(hp, 0, 100, 0, 1)`."
		)
	end
	return to_low + (x - from_low) / (from_high - from_low) * (to_high - to_low)
end

-- `now` moved towards `target` by at most `step`, never past it.
function V.move_towards(now: number, target: number, step: number): number
	if math.abs(target - now) <= step then
		return target
	end
	return now + math.sign(target - now) * step
end

-- i counted round in a circle from 0 to count - 1.
function V.wrap(i: number, count: number): number
	if count <= 0 then
		stop(
			"Maths.wrap counts round in a circle of "
				.. V.int_text(count)
				.. ", and a circle needs 1 or more. Give it a count like `Maths.wrap(i, 5)`."
		)
	end
	return i % count
end

-- Maths.smoothStep(a, b, x): 0 at `a` and before, 1 at `b` and after, and between them a
-- smooth climb that starts and ends slow. With both ends the same, a plain step.
function V.smooth_step(a: number, b: number, x: number): number
	if a == b then
		return if x < a then 0 else 1
	end
	local t = math.clamp((x - a) / (b - a), 0, 1)
	return t * t * (3 - 2 * t)
end

-- Maths.deltaAngle(a, b): the shortest turn from `a` to `b`, in degrees, from -180 to 180.
function V.delta_angle(a: number, b: number): number
	local d = (b - a) % 360
	if d > 180 then
		d -= 360
	end
	return d + 0
end

-- Maths.moveTowardsAngle(now, target, step): `now` turned towards `target` the short way,
-- by at most `step` degrees, never past it.
function V.move_towards_angle(now: number, target: number, step: number): number
	local d = V.delta_angle(now, target)
	if math.abs(d) <= step then
		return target
	end
	return now + math.sign(d) * step
end

-- Maths.lerpAngle(a, b, t): an angle between `a` and `b`, the short way round.
function V.lerp_angle(a: number, b: number, t: number): number
	return a + V.delta_angle(a, b) * t
end

-- Maths.bezier(start, bend, end, t), or (start, bendA, bendB, end, t): a point along a curve
-- from `start` to `end`, pulled towards the bends, for numbers or vectors.
function V.bezier(a, b, c, d, e, ...)
	local points, weights
	if e == nil then
		local t = d :: number
		local u = 1 - t
		points, weights = { a, b, c }, { u * u, 2 * u * t, t * t }
	else
		local t = e :: number
		local u = 1 - t
		points, weights = { a, b, c, d }, { u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t }
	end
	if type(a) == "number" then
		local total = 0
		for i, p in points do
			total += p * weights[i]
		end
		return total
	end
	local names = { ... }
	for i, p in points do
		missing(p, names[i], "the curve can't go through {}")
	end
	local total = V.vmul(a, 0)
	for i, p in points do
		total = V.vadd(total, V.vmul(p, weights[i]))
	end
	return total
end

-- Sine and cosine of an angle in degrees, exact at every quarter turn, so turning by 90
-- gives 0, not 0.0000000000000000612.
local quarter_sines = { [0] = 0, 1, 0, -1 }

@native function V.sin(x: number): number
	local turns = x / 90
	if turns == math.floor(turns) then
		return quarter_sines[turns % 4]
	end
	return math.sin(math.rad(x))
end

@native function V.cos(x: number): number
	return V.sin(x + 90)
end

function V.atan2(y: number, x: number): number
	return math.deg(math.atan2(y, x))
end

---------------------------------------------------------------------------------------------
-- Smooth noise: Maths.noise(x), (x, y) and (x, y, z), Perlin's gradient noise. Each whole
-- number along each way has a direction of its own, picked from a shuffled table of 256; a
-- value between them is blended smoothly from the directions around it. So the same place
-- always gives the same number, and places close together give numbers close together. The
-- table is shuffled from `Random.seed`'s number (by a little generator of its own, so asking
-- for noise never changes the random numbers), or at random when there's no seed.

local noise_table: { number }? = nil

-- Shuffles the table from `seed`, with a Lehmer generator (small, and the same everywhere).
local function noise_seed(seed: number)
	local state = seed % 2147483647
	if state <= 0 then
		state += 2147483646
	end
	local p = table.create(512)
	for i = 0, 255 do
		p[i + 1] = i
	end
	for i = 256, 2, -1 do
		state = (state * 48271) % 2147483647
		local j = state % i + 1
		p[i], p[j] = p[j], p[i]
	end
	for i = 1, 256 do
		p[i + 256] = p[i]
	end
	noise_table = p
end

-- Whole numbers along each way land a little after a lattice point, never on one (where
-- Perlin noise is always 0), so `Maths.noise(1)`, `(2)`, `(3)` … differ.
local NOISE_X, NOISE_Y, NOISE_Z = 0.4137, 0.2719, 0.6593
-- The largest Perlin noise can reach is sqrt(n / 4) with directions of length 1, so these
-- stretch it to fill -1 to 1.
local NOISE_1, NOISE_2, NOISE_3 = 2, math.sqrt(2), 2 / math.sqrt(3)
local HALF = math.sqrt(0.5)
local GRAD2 = { { 1, 0 }, { HALF, HALF }, { 0, 1 }, { -HALF, HALF }, { -1, 0 }, { -HALF, -HALF }, { 0, -1 }, { HALF, -HALF } }
local GRAD3 = {
	{ HALF, HALF, 0 },
	{ -HALF, HALF, 0 },
	{ HALF, -HALF, 0 },
	{ -HALF, -HALF, 0 },
	{ HALF, 0, HALF },
	{ -HALF, 0, HALF },
	{ HALF, 0, -HALF },
	{ -HALF, 0, -HALF },
	{ 0, HALF, HALF },
	{ 0, -HALF, HALF },
	{ 0, HALF, -HALF },
	{ 0, -HALF, -HALF },
}

local function fade(t: number): number
	return t * t * t * (t * (t * 6 - 15) + 10)
end

local function blend(a: number, b: number, t: number): number
	return a + (b - a) * t
end

local function noise_1(x: number): number
	local p = noise_table :: { number }
	local fx = math.floor(x)
	local xi = fx % 256
	x -= fx
	local function grad(h: number, d: number): number
		-- A slope from -1 to 1, never 0: 1/8, 2/8 … 8/8, either way.
		local g = (h % 8 + 1) / 8
		return if h % 16 >= 8 then -g * d else g * d
	end
	local n = blend(grad(p[xi + 1], x), grad(p[xi + 2], x - 1), fade(x))
	return n * NOISE_1
end

local function noise_2(x: number, y: number): number
	local p = noise_table :: { number }
	local fx, fy = math.floor(x), math.floor(y)
	local xi, yi = fx % 256, fy % 256
	x -= fx
	y -= fy
	local function grad(h: number, dx: number, dy: number): number
		local g = GRAD2[h % 8 + 1]
		return g[1] * dx + g[2] * dy
	end
	local a, b = p[xi + 1] + yi, p[xi + 2] + yi
	local u, v = fade(x), fade(y)
	local n = blend(
		blend(grad(p[a + 1], x, y), grad(p[b + 1], x - 1, y), u),
		blend(grad(p[a + 2], x, y - 1), grad(p[b + 2], x - 1, y - 1), u),
		v
	)
	return n * NOISE_2
end

local function noise_3(x: number, y: number, z: number): number
	local p = noise_table :: { number }
	local fx, fy, fz = math.floor(x), math.floor(y), math.floor(z)
	local xi, yi, zi = fx % 256, fy % 256, fz % 256
	x -= fx
	y -= fy
	z -= fz
	local function grad(h: number, dx: number, dy: number, dz: number): number
		local g = GRAD3[h % 12 + 1]
		return g[1] * dx + g[2] * dy + g[3] * dz
	end
	local a = p[xi + 1] + yi
	local aa, ab = p[a + 1] + zi, p[a + 2] + zi
	local b = p[xi + 2] + yi
	local ba, bb = p[b + 1] + zi, p[b + 2] + zi
	local u, v, w = fade(x), fade(y), fade(z)
	local n = blend(
		blend(
			blend(grad(p[aa + 1], x, y, z), grad(p[ba + 1], x - 1, y, z), u),
			blend(grad(p[ab + 1], x, y - 1, z), grad(p[bb + 1], x - 1, y - 1, z), u),
			v
		),
		blend(
			blend(grad(p[aa + 2], x, y, z - 1), grad(p[ba + 2], x - 1, y, z - 1), u),
			blend(grad(p[ab + 2], x, y - 1, z - 1), grad(p[bb + 2], x - 1, y - 1, z - 1), u),
			v
		),
		w
	)
	return n * NOISE_3
end

-- Maths.noise(x), (x, y) or (x, y, z): a number from -1 to 1.
function V.noise(x: number, y: number?, z: number?): number
	if noise_table == nil then
		noise_seed(random.whole(1, 2147483646))
	end
	local n
	if z ~= nil then
		n = noise_3(x + NOISE_X, (y :: number) + NOISE_Y, z + NOISE_Z)
	elseif y ~= nil then
		n = noise_2(x + NOISE_X, y + NOISE_Y)
	else
		n = noise_1(x + NOISE_X)
	end
	return math.clamp(n, -1, 1)
end

---------------------------------------------------------------------------------------------
-- Random. Each tool takes `g`, a game's own generator (`dice.int(1, 6)`), or nil for the
-- shared one (`Random.int(1, 6)`), and `name`, how the tool was written, for messages.

-- Random.float(): a number from 0 up to 1, the engine's when it gives them.
@native function V.random_float(g): number
	return random.float_of(g)
end

-- A whole number from `low` to `high`, both ends included.
@native function V.random_int(low: number, high: number, g, name: string?): number
	if low > high then
		local tool = name or "Random.int"
		stop(
			tool
				.. " picks a whole number from a low to a high, and its low ("
				.. V.int_text(low)
				.. ") is above its high ("
				.. V.int_text(high)
				.. "). Give the lower one first: `"
				.. tool
				.. "(1, 6)`."
		)
	end
	return random.whole(low, high, g)
end

-- Random.range(2.5, 7.5): a number from `low` up to `high`, as a float even between ints.
function V.random_range(g, low: number, high: number, name: string?): number
	if low > high then
		local tool = name or "Random.range"
		stop(
			tool
				.. " picks a number from a low up to a high, and its low ("
				.. V.float_text(low)
				.. ") is above its high ("
				.. V.float_text(high)
				.. "). Give the lower one first: `"
				.. tool
				.. "(2.5, 7.5)`."
		)
	end
	return low + (high - low) * random.float_of(g)
end

function V.chance(p: number, g): boolean
	return random.float_of(g) < p
end

-- A direction, length 1, any way round.
function V.direction(g)
	local z = random.float_of(g) * 2 - 1
	local around = random.float_of(g) * 2 * math.pi
	local r = math.sqrt(1 - z * z)
	return V.v3(r * math.cos(around), r * math.sin(around), z)
end

-- A place inside a circle of radius 1, every place as likely as any other: the square root
-- spreads them out, as there's more room further from the middle.
function V.inside_circle(g)
	local r = math.sqrt(random.float_of(g))
	local around = random.float_of(g) * 2 * math.pi
	return V.v2(r * math.cos(around), r * math.sin(around))
end

-- A place inside a ball of radius 1, every place as likely as any other.
function V.inside_sphere(g)
	local d = V.direction(g)
	return V.vmul(d, random.float_of(g) ^ (1 / 3))
end

-- `Random dice: 42;`: a game's own generator, from a whole number.
function V.own_random(seed: number?)
	if seed == nil then
		stop("The seed is nothing, so a generator can't start from it. Give it a whole number, like `Random dice: 42;`.")
	end
	return random.own(seed :: number)
end

-- Random.seed(42): random numbers repeat from here on, the same on every computer.
function V.seed(n: number?)
	if n == nil then
		stop("The seed is nothing, so random numbers can't start from it. Give it a whole number, like `Random.seed(42);`.")
	end
	random.seed(n % 2147483647)
	-- Noise follows the seed too, so a seeded world is the same every run.
	noise_seed(n)
end

V.same_rotation = same_rotation

---------------------------------------------------------------------------------------------
-- Vector sums and tools for a size the translator knows (0.31), so nothing asks the size
-- while running and each tool asks no other helper. Each works out exactly what the general
-- helper does, step by step in the same order, so every answer is the very same number.
-- `addmul` is `a + b * n` in one go, which skips making the vector `b * n` in between.
--
-- A vector can hold nothing in a part (`at.y: maybe;`), and maths on it can't be done. So when
-- a part is nothing, each of these hands the work to the general helper, with the names the
-- program wrote, and the general helper stops with a message naming the part (0.32).

@native function V.v2add(a, b, na: string?, nb: string?)
	if a.x == nil or a.y == nil or b.x == nil or b.y == nil then
		return V.vadd(a, b, na, nb)
	end
	return setmetatable({ x = a.x + b.x, y = a.y + b.y }, vector2_meta)
end

@native function V.v3add(a, b, na: string?, nb: string?)
	if a.x == nil or a.y == nil or a.z == nil or b.x == nil or b.y == nil or b.z == nil then
		return V.vadd(a, b, na, nb)
	end
	return setmetatable({ x = a.x + b.x, y = a.y + b.y, z = a.z + b.z }, vector3_meta)
end

@native function V.v2sub(a, b, na: string?, nb: string?)
	if a.x == nil or a.y == nil or b.x == nil or b.y == nil then
		return V.vsub(a, b, na, nb)
	end
	return setmetatable({ x = a.x - b.x, y = a.y - b.y }, vector2_meta)
end

@native function V.v3sub(a, b, na: string?, nb: string?)
	if a.x == nil or a.y == nil or a.z == nil or b.x == nil or b.y == nil or b.z == nil then
		return V.vsub(a, b, na, nb)
	end
	return setmetatable({ x = a.x - b.x, y = a.y - b.y, z = a.z - b.z }, vector3_meta)
end

@native function V.v2mul(v, n: number, name: string?)
	if v.x == nil or v.y == nil then
		return V.vmul(v, n, name)
	end
	return setmetatable({ x = v.x * n, y = v.y * n }, vector2_meta)
end

@native function V.v3mul(v, n: number, name: string?)
	if v.x == nil or v.y == nil or v.z == nil then
		return V.vmul(v, n, name)
	end
	return setmetatable({ x = v.x * n, y = v.y * n, z = v.z * n }, vector3_meta)
end

@native function V.v2addmul(a, b, n: number, na: string?, nb: string?)
	if a.x == nil or a.y == nil or b.x == nil or b.y == nil then
		return V.vaddmul(a, b, n, na, nb)
	end
	return setmetatable({ x = a.x + b.x * n, y = a.y + b.y * n }, vector2_meta)
end

@native function V.v3addmul(a, b, n: number, na: string?, nb: string?)
	if a.x == nil or a.y == nil or a.z == nil or b.x == nil or b.y == nil or b.z == nil then
		return V.vaddmul(a, b, n, na, nb)
	end
	return setmetatable({ x = a.x + b.x * n, y = a.y + b.y * n, z = a.z + b.z * n }, vector3_meta)
end

function V.v2submul(a, b, n: number, na: string?, nb: string?)
	if a.x == nil or a.y == nil or b.x == nil or b.y == nil then
		return V.vsubmul(a, b, n, na, nb)
	end
	return setmetatable({ x = a.x - b.x * n, y = a.y - b.y * n }, vector2_meta)
end

function V.v3submul(a, b, n: number, na: string?, nb: string?)
	if a.x == nil or a.y == nil or a.z == nil or b.x == nil or b.y == nil or b.z == nil then
		return V.vsubmul(a, b, n, na, nb)
	end
	return setmetatable({ x = a.x - b.x * n, y = a.y - b.y * n, z = a.z - b.z * n }, vector3_meta)
end

function V.v2div(v, n: number, message: string, name: string?)
	if n == 0 or v.x == nil or v.y == nil then
		return V.vdiv(v, n, message, name)
	end
	local by = 1 / n
	return setmetatable({ x = v.x * by, y = v.y * by }, vector2_meta)
end

function V.v3div(v, n: number, message: string, name: string?)
	if n == 0 or v.x == nil or v.y == nil or v.z == nil then
		return V.vdiv(v, n, message, name)
	end
	local by = 1 / n
	return setmetatable({ x = v.x * by, y = v.y * by, z = v.z * by }, vector3_meta)
end

function V.v2neg(v, name: string?)
	if v.x == nil or v.y == nil then
		return V.vneg(v, name)
	end
	return setmetatable({ x = v.x * -1, y = v.y * -1 }, vector2_meta)
end

function V.v3neg(v, name: string?)
	if v.x == nil or v.y == nil or v.z == nil then
		return V.vneg(v, name)
	end
	return setmetatable({ x = v.x * -1, y = v.y * -1, z = v.z * -1 }, vector3_meta)
end

function V.v2dot(a, b, na: string?, nb: string?): number
	if a.x == nil or a.y == nil or b.x == nil or b.y == nil then
		return V.dot(a, b, na, nb)
	end
	return a.x * b.x + a.y * b.y + 0
end

@native function V.v3dot(a, b, na: string?, nb: string?): number
	if a.x == nil or a.y == nil or a.z == nil or b.x == nil or b.y == nil or b.z == nil then
		return V.dot(a, b, na, nb)
	end
	return a.x * b.x + a.y * b.y + a.z * b.z
end

@native function V.v2length(v, name: string?): number
	local x, y = v.x, v.y
	if x == nil or y == nil then
		return V.length(v, name)
	end
	return math.sqrt(x * x + y * y + 0)
end

@native function V.v3length(v, name: string?): number
	local x, y, z = v.x, v.y, v.z
	if x == nil or y == nil or z == nil then
		return V.length(v, name)
	end
	return math.sqrt(x * x + y * y + z * z)
end

@native function V.v2normalized(v, name: string?)
	local x, y = v.x, v.y
	if x == nil or y == nil then
		return V.normalized(v, name)
	end
	local length = math.sqrt(x * x + y * y + 0)
	if length == 0 then
		return v
	end
	local by = 1 / length
	return setmetatable({ x = x * by, y = y * by }, vector2_meta)
end

@native function V.v3normalized(v, name: string?)
	local x, y, z = v.x, v.y, v.z
	if x == nil or y == nil or z == nil then
		return V.normalized(v, name)
	end
	local length = math.sqrt(x * x + y * y + z * z)
	if length == 0 then
		return v
	end
	local by = 1 / length
	return setmetatable({ x = x * by, y = y * by, z = z * by }, vector3_meta)
end

@native function V.v2distance(a, b, na: string?, nb: string?): number
	if a.x == nil or a.y == nil or b.x == nil or b.y == nil then
		return V.distance(a, b, na, nb)
	end
	local x, y = a.x - b.x, a.y - b.y
	return math.sqrt(x * x + y * y + 0)
end

@native function V.v3distance(a, b, na: string?, nb: string?): number
	if a.x == nil or a.y == nil or a.z == nil or b.x == nil or b.y == nil or b.z == nil then
		return V.distance(a, b, na, nb)
	end
	local x, y, z = a.x - b.x, a.y - b.y, a.z - b.z
	return math.sqrt(x * x + y * y + z * z)
end

function V.v2lerp(a, b, t: number, na: string?, nb: string?)
	if a.x == nil or a.y == nil or b.x == nil or b.y == nil then
		return V.vlerp(a, b, t, na, nb)
	end
	return setmetatable({ x = a.x + (b.x - a.x) * t, y = a.y + (b.y - a.y) * t }, vector2_meta)
end

function V.v3lerp(a, b, t: number, na: string?, nb: string?)
	if a.x == nil or a.y == nil or a.z == nil or b.x == nil or b.y == nil or b.z == nil then
		return V.vlerp(a, b, t, na, nb)
	end
	return setmetatable(
		{ x = a.x + (b.x - a.x) * t, y = a.y + (b.y - a.y) * t, z = a.z + (b.z - a.z) * t },
		vector3_meta
	)
end

-- `at.y: 0;` for a size and part the translator knows: no arithmetic, so a part that's
-- nothing is copied as it is, as `V.with` does.
function V.v2x(v, x: number)
	return setmetatable({ x = x, y = v.y }, vector2_meta)
end

function V.v2y(v, y: number)
	return setmetatable({ x = v.x, y = y }, vector2_meta)
end

function V.v3x(v, x: number)
	return setmetatable({ x = x, y = v.y, z = v.z }, vector3_meta)
end

function V.v3y(v, y: number)
	return setmetatable({ x = v.x, y = y, z = v.z }, vector3_meta)
end

function V.v3z(v, z: number)
	return setmetatable({ x = v.x, y = v.y, z = z }, vector3_meta)
end

---------------------------------------------------------------------------------------------
-- More vector tools (0.38). The two that a range check uses in every frame, `distanceSquared`
-- and `lengthSquared`, have a helper for each size, like `distanceTo` (0.31); the rest ask the
-- size themselves, and look for a part that's nothing first, as the general helpers do.

-- How far apart, squared: the distance without its square root, so it's quicker to find, and
-- compares the same way (`a.distanceSquared(b) < 10 * 10` when the distance is below 10).
function V.distsq(a, b, na: string?, nb: string?): number
	missing(a, na, "the distance can't be measured")
	missing(b, nb, "the distance can't be measured")
	local d = V.vsub(a, b)
	return V.dot(d, d)
end

@native function V.v2distsq(a, b, na: string?, nb: string?): number
	if a.x == nil or a.y == nil or b.x == nil or b.y == nil then
		return V.distsq(a, b, na, nb)
	end
	local x, y = a.x - b.x, a.y - b.y
	return x * x + y * y + 0
end

@native function V.v3distsq(a, b, na: string?, nb: string?): number
	if a.x == nil or a.y == nil or a.z == nil or b.x == nil or b.y == nil or b.z == nil then
		return V.distsq(a, b, na, nb)
	end
	local x, y, z = a.x - b.x, a.y - b.y, a.z - b.z
	return x * x + y * y + z * z
end

function V.lengthsq(v, name: string?): number
	missing(v, name, "{}'s length can't be found")
	return V.dot(v, v)
end

@native function V.v2lengthsq(v, name: string?): number
	local x, y = v.x, v.y
	if x == nil or y == nil then
		return V.lengthsq(v, name)
	end
	return x * x + y * y + 0
end

@native function V.v3lengthsq(v, name: string?): number
	local x, y, z = v.x, v.y, v.z
	if x == nil or y == nil or z == nil then
		return V.lengthsq(v, name)
	end
	return x * x + y * y + z * z
end

-- Whether any part of `v` is nothing, without calling anything: the quick question asked before
-- the work, so `missing` (which names the part) is called only when one is.
local function has_hole(v): boolean
	return v.x == nil or v.y == nil or (v.z == nil and getmetatable(v) == vector3_meta)
end

-- `v.limitLength(most)`: the same vector, shortened to `most` long if it's longer.
function V.limit_length(v, most: number, name: string?)
	if has_hole(v) then
		missing(v, name, "{} can't be shortened")
	end
	if most < 0 then
		local shown = name or "v"
		stop(
			shown
				.. ".limitLength("
				.. V.float_text(most)
				.. ") can't shorten a vector to below 0 long. Give it a length of 0 or more, like `"
				.. shown
				.. ".limitLength(5)`."
		)
	end
	local x, y, z = v.x, v.y, v.z
	local squared = x * x + y * y + (z or 0) * (z or 0)
	if squared <= most * most then
		return v
	end
	local by = most / math.sqrt(squared)
	if z ~= nil then
		return setmetatable({ x = x * by, y = y * by, z = z * by }, vector3_meta)
	end
	return setmetatable({ x = x * by, y = y * by }, vector2_meta)
end

-- `v.planeProjection(normal)`: `v` with the part going along `normal` taken away, so it lies flat
-- on a surface facing `normal`: a slope's direction, or sliding along a wall. A normal of length
-- 0 faces nowhere, and `v` stays as it is.
function V.plane_projection(v, normal, na: string?, nb: string?)
	if has_hole(v) then
		missing(v, na, "{} can't be laid on a surface")
	end
	if has_hole(normal) then
		missing(normal, nb, "a surface facing {} can't be found")
	end
	local nx, ny, nz = normal.x, normal.y, normal.z or 0
	local squared = nx * nx + ny * ny + nz * nz
	if squared == 0 then
		return v
	end
	local by = (v.x * nx + v.y * ny + (v.z or 0) * nz) / squared
	if v.z ~= nil then
		return setmetatable({ x = v.x - nx * by, y = v.y - ny * by, z = v.z - nz * by }, vector3_meta)
	end
	return setmetatable({ x = v.x - nx * by + 0, y = v.y - ny * by + 0 }, vector2_meta)
end

-- `a.signedAngleTo(b)` for Vector2s: the turn from `a` to `b` in degrees, from -180 to 180,
-- above 0 from x towards y (as `rotated` turns). For Vector3s, `axis` says which way round is
-- above 0: the way `Rotation.around(axis, degrees)` turns. 0 when either has no length.
function V.signed_angle(a, b, axis, na: string?, nb: string?, nc: string?): number
	if has_hole(a) then
		missing(a, na, "the angle can't be measured")
	end
	if has_hole(b) then
		missing(b, nb, "the angle can't be measured")
	end
	if axis == nil then
		local cross = a.x * b.y - a.y * b.x
		local dot = a.x * b.x + a.y * b.y
		if cross == 0 and dot == 0 then
			return 0
		end
		return math.deg(math.atan2(cross, dot)) + 0
	end
	if has_hole(axis) then
		missing(axis, nc, "the angle can't be measured around {}")
	end
	local angle = V.angle(a, b)
	local cx, cy, cz = a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x
	if cx * axis.x + cy * axis.y + cz * axis.z < 0 then
		return -angle
	end
	return angle
end

---------------------------------------------------------------------------------------------
-- More maths (0.38), with angles in degrees.

-- An answer in degrees, tidied when it's a hair's breadth from a whole degree, so
-- `Maths.asin(0.5)` is 30.0, not 30.000000000000004.
local function tidy_degrees(r: number): number
	local d = math.deg(r)
	local whole = math.round(d)
	if math.abs(d - whole) < 1e-9 then
		d = whole
	end
	if d == -180 then
		return 180 -- half a turn either way: written the one way
	end
	return d + 0
end

-- Exact at every eighth of a turn: 0, 1, nothing (straight up), -1, and round again.
local eighth_tangents = { [0] = 0, 1, false, -1 }

function V.tan(x: number): number
	local eighths = x / 45
	if eighths == math.floor(eighths) then
		local t = eighth_tangents[eighths % 4]
		if t == false then
			stop(
				"Maths.tan("
					.. V.float_text(x)
					.. ") has no answer: at 90 degrees, and every 180 from there, a slope is straight up, too steep for a number. Keep the angle away from them, like `Maths.tan(Maths.clamp(angle, -89, 89))`."
			)
		end
		return t
	end
	return math.tan(math.rad(x))
end

local function within_one(tool: string, x: number)
	if x < -1 or x > 1 or x ~= x then
		stop(
			"Maths."
				.. tool
				.. " takes a number from -1 to 1, and "
				.. V.float_text(x)
				.. " is outside that. Keep it within with Maths.clamp: `Maths."
				.. tool
				.. "(Maths.clamp(x, -1, 1))`."
		)
	end
end

function V.asin(x: number): number
	within_one("asin", x)
	return tidy_degrees(math.asin(x))
end

function V.acos(x: number): number
	within_one("acos", x)
	return tidy_degrees(math.acos(x))
end

function V.atan(x: number): number
	return tidy_degrees(math.atan(x))
end

-- Maths.log(x), the natural logarithm, or Maths.log(x, base).
function V.log(x: number, base: number?): number
	if x <= 0 then
		stop(
			"Maths.log("
				.. V.float_text(x)
				.. ") has no answer: a logarithm is only for numbers above 0. Ask first: `is x > 0? then { … }`."
		)
	end
	if base == nil then
		return math.log(x)
	end
	if base <= 0 or base == 1 then
		stop(
			"Maths.log counts in a base above 0 other than 1, and the base given is "
				.. V.float_text(base)
				.. ". Give it a base like 10 or 2: `Maths.log(x, 10)`."
		)
	end
	return math.log(x, base)
end

function V.exp(x: number): number
	local result = math.exp(x)
	if result == math.huge then
		stop(
			"Maths.exp("
				.. V.float_text(x)
				.. ") is too big to be a number. Keep the number below about 709, like with `Maths.min(x, 700)`."
		)
	end
	return result
end

local function step_above_zero(step: number)
	if step <= 0 or step ~= step then
		stop(
			"Maths.snap rounds to the nearest step, and a step of "
				.. V.float_text(step)
				.. " can't be stepped along. Give it a step above 0, like `Maths.snap(x, 0.5)`."
		)
	end
end

-- Maths.snap(x, step): `x` rounded to the nearest whole number of steps.
function V.snap(x: number, step: number): number
	step_above_zero(step)
	return math.round(x / step) * step + 0
end

function V.vsnap(v, step: number, name: string?)
	if has_hole(v) then
		missing(v, name, "{} can't be snapped")
	end
	step_above_zero(step)
	local x, y = math.round(v.x / step) * step + 0, math.round(v.y / step) * step + 0
	if v.z ~= nil then
		return setmetatable({ x = x, y = y, z = math.round(v.z / step) * step + 0 }, vector3_meta)
	end
	return setmetatable({ x = x, y = y }, vector2_meta)
end

---------------------------------------------------------------------------------------------
-- More rotation tools (0.38). A rotation keeps its degrees, and its quaternion (`qw`, `qx`,
-- `qy`, `qz`) for turning one turn by another. Turning a direction uses the rotation's grid of
-- nine numbers (the directions right, up and forward it turns to), worked out from its degrees
-- the first time it's needed and kept in it, so each turn after is nine multiplications.

-- A rotation from a quaternion of length 1, kept as it is. Its degrees (z, then x, then y, as
-- V.rot makes them) are worked out the first time they're read, so turns put together one after
-- another (`r * step` every frame) cost only the putting together.
@native function V.rot_q(w: number, x: number, y: number, z: number)
	return setmetatable({ qw = w, qx = x, qy = y, qz = z }, rotation_meta)
end

-- The degrees of a rotation made by V.rot_q, worked out from its quaternion and kept in it.
local function degrees_of(r)
	local w, x, y, z = r.qw, r.qx, r.qy, r.qz
	local m12 = 2 * (y * z - w * x)
	local pitch, yaw, roll
	if math.abs(m12) < 0.9999999 then
		pitch = math.asin(-m12)
		yaw = math.atan2(2 * (x * z + w * y), 1 - 2 * (x * x + y * y))
		roll = math.atan2(2 * (x * y + w * z), 1 - 2 * (x * x + z * z))
	else
		pitch = math.asin(math.clamp(-m12, -1, 1))
		yaw = math.atan2(-2 * (x * z - w * y), 1 - 2 * (y * y + z * z))
		roll = 0
	end
	r.dx, r.dy, r.dz = tidy_degrees(pitch), tidy_degrees(yaw), tidy_degrees(roll)
end

-- Kept apart from `x`, `y` and `z`, so a rotation made from degrees (which has those itself) and
-- one made from a quaternion stay told apart, and each turns directions the same way every time,
-- whether or not its degrees have been read.
local degrees_kept = { x = "dx", y = "dy", z = "dz" }

rotation_meta.__index = function(r, part)
	local kept = degrees_kept[part]
	if kept ~= nil and rawget(r, "qw") ~= nil then
		local d = rawget(r, kept)
		if d == nil then
			degrees_of(r)
			d = rawget(r, kept)
		end
		return d
	end
	return nil
end

-- A number a hair's breadth from -1, 0 or 1 made exactly that, so a turn put together from
-- quarter turns turns [0, 0, 1] to exactly [1, 0, 0].
@native local function tidy_unit(v: number): number
	if v > -1e-12 and v < 1e-12 then
		return 0
	elseif v > 1 - 1e-12 then
		return 1
	elseif v < -1 + 1e-12 then
		return -1
	end
	return v
end

-- The grid of a rotation made by V.rot_q, straight from its quaternion: no sines, no cosines.
local function quaternion_grid(r)
	local w, x, y, z = r.qw, r.qx, r.qy, r.qz
	local xx, yy, zz = x * x, y * y, z * z
	local xy, xz, yz, wx, wy, wz = x * y, x * z, y * z, w * x, w * y, w * z
	r.rx, r.ry, r.rz = tidy_unit(1 - 2 * (yy + zz)), tidy_unit(2 * (xy + wz)), tidy_unit(2 * (xz - wy))
	r.ux, r.uy, r.uz = tidy_unit(2 * (xy - wz)), tidy_unit(1 - 2 * (xx + zz)), tidy_unit(2 * (yz + wx))
	r.fx, r.fy, r.fz = tidy_unit(2 * (xz + wy)), tidy_unit(2 * (yz - wx)), tidy_unit(1 - 2 * (xx + yy))
end

-- The nine numbers that turn a direction: where right, up and forward go. Worked out once,
-- from the degrees with V.sin and V.cos, which are exact at every quarter turn, so turning by
-- [0, 90, 0] gives whole numbers, as `forward()` does.
local function turning_grid(r)
	if rawget(r, "x") == nil then
		quaternion_grid(r)
		return
	end
	local cx, sx = V.cos(r.x), V.sin(r.x)
	local cy, sy = V.cos(r.y), V.sin(r.y)
	local cz, sz = V.cos(r.z), V.sin(r.z)
	-- Right ([1, 0, 0] turned), up ([0, 1, 0] turned) and forward ([0, 0, 1] turned).
	r.rx, r.ry, r.rz = cz * cy + sz * sx * sy, sz * cx, -cz * sy + sz * sx * cy
	r.ux, r.uy, r.uz = -sz * cy + cz * sx * sy, cz * cx, sz * sy + cz * sx * cy
	r.fx, r.fy, r.fz = cx * sy, -sx, cx * cy
end

function V.right(r)
	if r.rx == nil then
		turning_grid(r)
	end
	return setmetatable({ x = r.rx + 0, y = r.ry + 0, z = r.rz + 0 }, vector3_meta)
end

function V.up(r)
	if r.rx == nil then
		turning_grid(r)
	end
	return setmetatable({ x = r.ux + 0, y = r.uy + 0, z = r.uz + 0 }, vector3_meta)
end

-- `facing * v`: the direction `v` turned by the rotation.
@native function V.turn(r, v, name: string?)
	local x, y, z = v.x, v.y, v.z
	if x == nil or y == nil or z == nil then
		missing(v, name, "{} can't be turned")
	end
	local rx = rawget(r, "rx")
	if rx == nil then
		if rawget(r, "x") == nil then
			-- Freshly put together (`facing * step` every frame): turned straight from its
			-- quaternion, without working out its degrees or keeping a grid it may never reuse.
			local w, qx, qy, qz = r.qw, r.qx, r.qy, r.qz
			local xx, yy, zz = qx * qx, qy * qy, qz * qz
			local xy, xz, yz, wx, wy, wz = qx * qy, qx * qz, qy * qz, w * qx, w * qy, w * qz
			local ax, ay, az = tidy_unit(1 - 2 * (yy + zz)), tidy_unit(2 * (xy + wz)), tidy_unit(2 * (xz - wy))
			local bx, by, bz = tidy_unit(2 * (xy - wz)), tidy_unit(1 - 2 * (xx + zz)), tidy_unit(2 * (yz + wx))
			local cx, cy, cz = tidy_unit(2 * (xz + wy)), tidy_unit(2 * (yz - wx)), tidy_unit(1 - 2 * (xx + yy))
			return setmetatable({
				x = ax * x + bx * y + cx * z,
				y = ay * x + by * y + cy * z,
				z = az * x + bz * y + cz * z,
			}, vector3_meta)
		end
		turning_grid(r)
		rx = r.rx
	end
	return setmetatable({
		x = rx * x + r.ux * y + r.fx * z,
		y = r.ry * x + r.uy * y + r.fy * z,
		z = r.rz * x + r.uz * y + r.fz * z,
	}, vector3_meta)
end

-- `a * b`: turned by `a`, then by `b`.
@native function V.rot_then(a, b)
	local aw, ax, ay, az = a.qw, a.qx, a.qy, a.qz
	local bw, bx, by, bz = b.qw, b.qx, b.qy, b.qz
	return V.rot_q(
		bw * aw - bx * ax - by * ay - bz * az,
		bw * ax + bx * aw + by * az - bz * ay,
		bw * ay - bx * az + by * aw + bz * ax,
		bw * az + bx * ay - by * ax + bz * aw
	)
end

-- `facing.inverse()`: the turn that undoes it.
function V.rot_inverse(r)
	return V.rot_q(r.qw, -r.qx, -r.qy, -r.qz)
end

-- `a.angleTo(b)`: how far apart two rotations are, in degrees, the short way round (0 to 180).
function V.rot_angle(a, b): number
	local d = math.abs(a.qw * b.qw + a.qx * b.qx + a.qy * b.qy + a.qz * b.qz)
	if d >= 1 then
		return 0
	end
	return tidy_degrees(2 * math.acos(d))
end

-- `a.lerp(b, t)`: a rotation between, the short way round, as a tween of a rotation slides.
function V.rot_lerp(a, b, t: number)
	return V.rot_slide(a, b, t)
end

-- `a.rotateTowards(b, step)`: turned towards `b` the short way, by at most `step` degrees. The
-- same as `a.lerp(b, step / a.angleTo(b))`, worked out with one arc cosine instead of two: a
-- thousand units turn towards their targets every frame.
@native function V.rot_move(a, b, step: number)
	local aw, ax, ay, az = a.qw, a.qx, a.qy, a.qz
	local bw, bx, by, bz = b.qw, b.qx, b.qy, b.qz
	local d = aw * bw + ax * bx + ay * by + az * bz
	local near = math.abs(d)
	if near >= 1 then
		return b
	end
	local half = math.acos(near)
	local angle = tidy_degrees(2 * half)
	if angle <= step or angle == 0 then
		return b
	end
	if step <= 0 then
		return a
	end
	local along = step / angle
	if d < 0 then
		bw, bx, by, bz = -bw, -bx, -by, -bz
	end
	local s, t
	if near > 0.9995 then
		s, t = 1 - along, along
	else
		local sin = math.sin(half)
		s, t = math.sin((1 - along) * half) / sin, math.sin(along * half) / sin
	end
	local w, x, y, z = s * aw + t * bw, s * ax + t * bx, s * ay + t * by, s * az + t * bz
	local length = math.sqrt(w * w + x * x + y * y + z * z)
	return V.rot_q(w / length, x / length, y / length, z / length)
end

-- Rotation.around(axis, degrees): a turn of `degrees` about `axis`, the way a screw turns into
-- the way the axis points. An axis of length 0 points nowhere: no turn.
function V.rot_around(axis, degrees: number, name: string?)
	if has_hole(axis) then
		missing(axis, name, "Rotation.around can't turn around {}")
	end
	local x, y, z = axis.x, axis.y, axis.z
	local length = math.sqrt(x * x + y * y + z * z)
	if length == 0 then
		return V.rot(0, 0, 0)
	end
	local s = V.sin(degrees / 2) / length
	return V.rot_q(V.cos(degrees / 2), x * s, y * s, z * s)
end

-- Rotation.between(from, to): the shortest turn that takes direction `from` to direction `to`.
-- Either of length 0: no turn. Opposite ways: half a turn about up, or about right when they
-- point straight up and down.
function V.rot_from_to(from, to, na: string?, nb: string?)
	if has_hole(from) then
		missing(from, na, "Rotation.between can't turn from {}")
	end
	if has_hole(to) then
		missing(to, nb, "Rotation.between can't turn to {}")
	end
	local fl, tl = V.v3length(from), V.v3length(to)
	if fl == 0 or tl == 0 then
		return V.rot(0, 0, 0)
	end
	local fx, fy, fz = from.x / fl, from.y / fl, from.z / fl
	local tx, ty, tz = to.x / tl, to.y / tl, to.z / tl
	local d = fx * tx + fy * ty + fz * tz
	if d > 1 - 1e-12 then
		return V.rot(0, 0, 0)
	end
	if d < -1 + 1e-12 then
		-- Half a turn about an axis at right angles to `from`: up, as near as it can be (up with
		-- the part along `from` taken away), or right when `from` points straight up or down.
		local ax, ay, az = -fy * fx, 1 - fy * fy, -fy * fz
		if ax * ax + ay * ay + az * az < 1e-12 then
			ax, ay, az = 1 - fx * fx, -fx * fy, -fx * fz
		end
		local l = math.sqrt(ax * ax + ay * ay + az * az)
		return V.rot_q(0, ax / l, ay / l, az / l)
	end
	local w, x, y, z = 1 + d, fy * tz - fz * ty, fz * tx - fx * tz, fx * ty - fy * tx
	local l = math.sqrt(w * w + x * x + y * y + z * z)
	return V.rot_q(w / l, x / l, y / l, z / l)
end

-- Rotation.lookAt(from, to, up): facing from `from` towards `to`, rolled so its own up is as
-- near `up` as it can be. An up of length 0, or along the way it faces, says nothing about
-- roll: it faces as Rotation.lookAt(from, to) does.
function V.look_at_up(from, to, up, na: string?, nb: string?, nc: string?)
	if has_hole(up) then
		missing(up, nc, "Rotation.lookAt can't keep {} up")
	end
	local face = V.look_at(from, to, na, nb)
	local d = V.vsub(to, from)
	local dl = V.v3length(d)
	if dl == 0 then
		return face
	end
	local fx, fy, fz = d.x / dl, d.y / dl, d.z / dl
	-- Right is up crossed with forward, and the rotation's own up is forward crossed with right.
	local rx, ry, rz = up.y * fz - up.z * fy, up.z * fx - up.x * fz, up.x * fy - up.y * fx
	local rl = math.sqrt(rx * rx + ry * ry + rz * rz)
	if rl < 1e-9 * math.max(1, V.v3length(up)) then
		return face
	end
	rx, ry, rz = rx / rl, ry / rl, rz / rl
	local ux, uy, uz = fy * rz - fz * ry, fz * rx - fx * rz, fx * ry - fy * rx
	-- The quaternion of the grid whose columns are right, up and forward.
	local m00, m01, m02 = rx, ux, fx
	local m10, m11, m12 = ry, uy, fy
	local m20, m21, m22 = rz, uz, fz
	local trace = m00 + m11 + m22
	local w, x, y, z
	if trace > 0 then
		local s = 0.5 / math.sqrt(trace + 1)
		w, x, y, z = 0.25 / s, (m21 - m12) * s, (m02 - m20) * s, (m10 - m01) * s
	elseif m00 > m11 and m00 > m22 then
		local s = 2 * math.sqrt(1 + m00 - m11 - m22)
		w, x, y, z = (m21 - m12) / s, 0.25 * s, (m01 + m10) / s, (m02 + m20) / s
	elseif m11 > m22 then
		local s = 2 * math.sqrt(1 + m11 - m00 - m22)
		w, x, y, z = (m02 - m20) / s, (m01 + m10) / s, 0.25 * s, (m12 + m21) / s
	else
		local s = 2 * math.sqrt(1 + m22 - m00 - m11)
		w, x, y, z = (m10 - m01) / s, (m02 + m20) / s, (m12 + m21) / s, 0.25 * s
	end
	local l = math.sqrt(w * w + x * x + y * y + z * z)
	return V.rot_q(w / l, x / l, y / l, z / l)
end
