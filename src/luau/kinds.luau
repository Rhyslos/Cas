---------------------------------------------------------------------------------------------
-- Values of any type: what kind each is, showing and comparing them, and checking them as
-- they're taken out of a plain Array.
--
-- A plain Array holds anything, so a float going into one is kept in a box ({f = 1.5}): Luau
-- can't tell 3.0 from 3 otherwise, and Cas always shows a float with its point.

local float_box = { __cas = "float" }

function V.boxf(x: number?)
	if x == nil then
		return nil
	end
	return setmetatable({ f = x }, float_box)
end

local function is_option(x): boolean
	return type(x) == "table" and getmetatable(x) == nil and rawget(x, "path") ~= nil
end

-- What kind of value something is, as a type's word: "int", "Array(int)", "Dog".
local function kind(x): string
	local t = type(x)
	if t == "number" then
		return "int"
	elseif t == "string" then
		return "string"
	elseif t == "boolean" then
		return "bool"
	elseif t == "function" then
		return "method"
	elseif t ~= "table" then
		return "value"
	end
	if is_option(x) then
		return x.state
	end
	if rawget(x, "__module") == true then
		return "Blueprint"
	end
	local meta = getmetatable(x)
	if meta == float_box then
		return "float"
	elseif meta == nil then
		return "value"
	elseif rawget(meta, "word") then
		return meta.word
	elseif meta == Big then
		return "bigInt"
	elseif rawget(meta, "__name") then
		return meta.__name
	end
	return "value"
end
V.kind = kind

-- A kind in words, with "a" or "an": "an `int`", "text".
local function described(x): string
	if V.gone(x) then
		return "nothing"
	end
	local k = kind(x)
	if k == "string" then
		return "text"
	end
	local an = string.match(k, "^[AEIOUaeiou]") ~= nil
	return (if an then "an `" else "a `") .. k .. "`"
end

-- A number shown with the pattern after a `:` in text's braces (`"{price:0.00}"`): `plus` puts
-- a + in front of 0 and above, `zeros` fills the whole part with zeros in front to that many
-- digits, `width` fills the whole text with spaces in front, and `decimals` rounds as
-- `.decimals` does. nothing shows as no text, as it does without a pattern.
function V.patterned(x, plus: boolean, zeros: number, width: number, decimals: number?, written: string, pattern: string): string
	if V.gone(x) then
		return ""
	end
	local minus, digits
	local n = if type(x) == "number" then x elseif type(x) == "table" and getmetatable(x) == float_box then x.f else nil
	if n ~= nil then
		if n ~= n or n == math.huge or n == -math.huge then
			return V.float_text(n)
		end
		digits = string.format("%." .. (decimals or 0) .. "f", math.abs(n))
		minus = n < 0 and string.match(digits, "^[0.]+$") == nil -- never "-0.00"
	elseif kind(x) == "bigInt" then
		digits = V.big_text(x)
		minus = string.sub(digits, 1, 1) == "-"
		if minus then
			digits = string.sub(digits, 2)
		end
		if decimals and decimals > 0 then
			digits ..= "." .. string.rep("0", decimals)
		end
	else
		stop(
			"`" .. written .. "` is " .. described(x) .. ", so `:" .. pattern
				.. "` can't format it. Patterns are for numbers: `\"{gold:000}\"` gives `007`, `\"{price:0.00}\"` gives `3.50`."
		)
	end
	local point = string.find(digits, ".", 1, true)
	local whole = if point then point - 1 else #digits
	if whole < zeros then
		digits = string.rep("0", zeros - whole) .. digits
	end
	local out = (if minus then "-" elseif plus then "+" else "") .. digits
	if #out < width then
		out = string.rep(" ", width - #out) .. out
	end
	return out
end

-- A value as text, whatever its type. `float` says plain numbers are floats (inside an
-- Array(float), whose numbers aren't boxed). Text inside an array shows in quotes. `seen` holds
-- the modules being shown now, the outermost first, so one that holds itself, or holds one
-- that points back, shows as `…` instead of going round for ever.
local show

-- How many modules deep a module shows in full: deeper ones show as `Goblin { … }`.
local MODULES_SHOWN = 3

-- A module as text, as it's written: its name, then its state and fields in braces,
-- `Goblin { state: Calm, hp: 10, name: "Grub" }`. Its state comes first, then its fields in
-- the order they're written in (those it gets with `like` first).
local function show_module(x, meta, seen): string
	local name = rawget(meta, "__shown") or meta.__name
	seen = seen or {}
	if seen[x] then
		return "…"
	end
	local fields = {}
	local at = meta
	while at ~= nil do
		local own = rawget(at, "__fields")
		if own then
			table.insert(fields, 1, own)
		end
		at = rawget(at, "__parent")
	end
	local state = rawget(x, "v_state")
	if #fields == 0 and state == nil then
		return name
	end
	if #seen >= MODULES_SHOWN then
		return name .. " { … }"
	end
	seen[x] = true
	table.insert(seen, x)
	local parts = {}
	if state ~= nil then
		parts[1] = "state: " .. state.path
	end
	local done = {}
	for _, own in fields do
		for _, f in own do
			local key = f[1]
			if not done[key] then
				done[key] = true
				parts[#parts + 1] = f[2] .. ": " .. show(rawget(x, key), f[3], true, seen)
			end
		end
	end
	table.remove(seen)
	seen[x] = nil
	return name .. " { " .. table.concat(parts, ", ") .. " }"
end

function show(x, float: boolean?, inside: boolean?, seen): string
	local t = type(x)
	if x == nil or x == NONE then
		return "nothing"
	elseif t == "number" then
		return if float then V.float_text(x) else V.int_text(x)
	elseif t == "string" then
		return if inside then "\"" .. x .. "\"" else x
	elseif t == "boolean" then
		return tostring(x)
	elseif t == "function" then
		return "method"
	end
	if is_option(x) then
		return x.path
	end
	if rawget(x, "__module") == true then
		-- A module's template, held as a kind (decision 162): its name.
		return rawget(x, "__shown") or x.__name
	end
	if V.gone(x) then
		return "nothing"
	end
	local meta = getmetatable(x)
	if meta == float_box then
		return V.float_text(x.f)
	end
	local cas = meta and rawget(meta, "__cas")
	if cas == "Array" then
		local floats = meta.of == "float"
		local vs = x.vs
		local parts = {}
		if vs == nil then
			for i = 1, #x do
				parts[i] = show(x[i], floats, true, seen)
			end
		else
			local in_order = true
			local i = 0
			for _, k in x.ks do
				if k ~= HOLE then
					if k ~= i then
						in_order = false
					end
					i += 1
				end
			end
			for _, k in x.ks do
				if k ~= HOLE then
					local item = show(vs[k], floats, true, seen)
					if not in_order then
						item = show(k, false, true) .. ": " .. item
					end
					parts[#parts + 1] = item
				end
			end
		end
		return "[" .. table.concat(parts, ", ") .. "]"
	elseif cas == "Grid" then
		local floats = meta.of == "float"
		local rows = {}
		for y = 0, x.h - 1 do
			local row = {}
			for i = 1, x.w do
				row[i] = show(x.cells[y * x.w + i], floats, true, seen)
			end
			rows[#rows + 1] = "[" .. table.concat(row, ", ") .. "]"
		end
		return "[" .. table.concat(rows, ", ") .. "]"
	elseif cas == "Vector2" then
		return "[" .. V.float_text(x.x) .. ", " .. V.float_text(x.y) .. "]"
	elseif cas == "Vector3" or cas == "Rotation" then
		return "[" .. V.float_text(x.x) .. ", " .. V.float_text(x.y) .. ", " .. V.float_text(x.z) .. "]"
	elseif cas == "Colour" then
		return "["
			.. V.float_text(x.r)
			.. ", "
			.. V.float_text(x.g)
			.. ", "
			.. V.float_text(x.b)
			.. ", "
			.. V.float_text(x.a)
			.. "]"
	elseif cas == "Data" then
		-- As it's written, with its name in front: Move { speed: 9.0, clip: "sprint" }
		local parts = table.create(#meta.keys)
		for i, k in meta.keys do
			parts[i] = meta.names[i] .. ": " .. show(x[k], meta.floats[k], true, seen)
		end
		return (meta.shown or meta.word) .. " { " .. table.concat(parts, ", ") .. " }"
	elseif meta == Big then
		return V.big_text(x)
	elseif meta and rawget(meta, "__module") then
		return show_module(x, meta, seen)
	elseif meta and rawget(meta, "__name") then
		return rawget(meta, "__shown") or meta.__name
	elseif meta and rawget(meta, "__shown") then
		-- A host's own thing, standing in for a module of its library: its name, as the host
		-- gives it.
		return meta.__shown
	end
	return "value"
end
V.show_any = show

function V.show(x): string
	return show(x)
end

-- `==` between values whose type isn't known before running: from a plain Array, keys,
-- vectors, rotations, colours and data blocks (every value the same). A destroyed module
-- counts as nothing.
function V.equal(a, b): boolean
	if V.gone(a) or V.gone(b) then
		return V.gone(a) and V.gone(b)
	end
	if rawequal(a, b) then
		return true
	end
	if type(a) ~= "table" and type(b) ~= "table" then
		return a == b
	end
	local ma, mb = getmetatable(a :: any), getmetatable(b :: any)
	if ma == float_box then
		return V.equal(a.f, b)
	elseif mb == float_box then
		return V.equal(a, b.f)
	end
	if type(a) ~= "table" or type(b) ~= "table" or ma ~= mb or ma == nil then
		return false
	end
	local cas = rawget(ma, "__cas")
	if cas == "Vector2" then
		return a.x == b.x and a.y == b.y
	elseif cas == "Vector3" then
		return a.x == b.x and a.y == b.y and a.z == b.z
	elseif cas == "Rotation" then
		return V.same_rotation(a, b)
	elseif cas == "Colour" then
		return a.r == b.r and a.g == b.g and a.b == b.b and a.a == b.a
	elseif cas == "Data" then
		for _, k in ma.keys do
			local x, y = a[k], b[k]
			-- Arrays and grids inside data blocks are copies, so they're compared item by item.
			if V.is_held(x) and V.is_held(y) then
				if not V.same_held(x, y) then
					return false
				end
			elseif not V.equal(x, y) then
				return false
			end
		end
		return true
	elseif ma == Big then
		return V.big_same(a, b)
	end
	return false
end

---------------------------------------------------------------------------------------------
-- Taking a value out of a plain Array, or out of a key, into a typed place: it's checked to
-- be of that type. `before` and `after` go either side of what it really is, in the message.
-- Nothing (and a destroyed module) goes anywhere, as everywhere in Cas.

local function wrong(x, before: string, after: string): never
	stop(before .. described(x) .. after)
end

function V.as_int(x, before: string, after: string)
	if x == nil or type(x) == "number" then
		return x
	end
	return wrong(x, before, after)
end

function V.as_float(x, before: string, after: string)
	if x == nil or type(x) == "number" then
		return x
	elseif getmetatable(x) == float_box then
		return x.f
	end
	return wrong(x, before, after)
end

function V.as_big(x, before: string, after: string)
	if x == nil then
		return nil
	elseif type(x) == "number" then
		return V.big(x)
	elseif kind(x) == "bigInt" then
		return x
	end
	return wrong(x, before, after)
end

function V.as_bool(x, before: string, after: string)
	if x == nil or type(x) == "boolean" then
		return x
	end
	return wrong(x, before, after)
end

function V.as_text(x, before: string, after: string)
	if x == nil or type(x) == "string" then
		return x
	end
	return wrong(x, before, after)
end

function V.as_option(x, state, before: string, after: string)
	if x == nil or (is_option(x) and state[x.path] == x) then
		return x
	end
	return wrong(x, before, after)
end

function V.as_module(x, module, before: string, after: string)
	if x == nil or V.gone(x) or V.like(x, module) then
		return x
	end
	return wrong(x, before, after)
end

function V.as_can(x, ability: string, before: string, after: string)
	if x == nil or V.gone(x) or V.can(x, ability) then
		return x
	end
	return wrong(x, before, after)
end

-- A key: text, a state's option or a whole number.
function V.as_key(x, before: string, after: string)
	if x == nil or type(x) == "string" or type(x) == "number" or is_option(x) or V.is_module(x) then
		return x
	end
	return wrong(x, before, after)
end

-- An array, grid, vector, rotation or colour, by its type's word: "Array(int)", "Vector3".
function V.as_kind(x, word: string, before: string, after: string)
	if x == nil or kind(x) == word then
		return x
	end
	return wrong(x, before, after)
end

-- `new things[0]`, where `things` is a plain Array: the item must be a kind (a module's
-- template) for a module to be made from it (decision 175).
function V.as_template(x, written: string)
	if type(x) == "table" and rawget(x, "__module") == true then
		return x
	end
	if x == nil or x == NONE then
		stop(written .. " is nothing, so no module can be made from it. Ask first: `is " .. written .. " != nothing? then { … }`.")
	end
	stop(
		written
			.. " is "
			.. described(x)
			.. ", not a blueprint, so no module can be made from it. Keep blueprints in an `Array(Blueprint(…))` that names their module, so this is found before running."
	)
end
