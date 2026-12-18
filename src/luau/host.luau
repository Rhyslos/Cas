---------------------------------------------------------------------------------------------
-- What a host uses (RULEBOOK section 18). A host, such as a game engine, gives a program its
-- library (a Cas file, read like any other) and fields every module gets (`entity`, say).
--
-- Before running the program, the host may set `V.hosted`: modules of its library by name,
-- each a table of methods by name, which take the place of the methods written in the library
-- (often just stand-ins, for running outside the host), and, under `fields`, each field's
-- `get` and `set`, for the host's own stand-ins (`V.stand_in`). Each method is called with the
-- module and the values given, as Cas gives them (an option is read with `V.option_path`, a
-- vector made with `V.vector2(x, y)`: the stable helpers are near the end of this file).
-- `V.fill_hosted` checks it all against the library as the program starts.
--
-- It puts a module on one of its things with `V.attach(name, fields)`: a new module of the
-- template `name`, its host's fields given in `fields` ({ entity = … }) before its `init`
-- runs.

-- The host's own handle for each of its stand-ins (`V.stand_in`'s third value, 0.40): a number
-- or text Cas keeps for the host and never uses, handed back beside the stand-in.
local stand_in_handles = setmetatable({}, { __mode = "k" })

-- Each single module once it's made (`V.made_single`, as the program starts), by its template,
-- so a host can reach it by name (0.40).
local singles_made = setmetatable({}, { __mode = "k" })

function V.made_single(module, made)
	singles_made[module] = made
	return made
end

-- The template called `name`: by its inside name or as written.
local function template(name: string)
	local modules = V.modules or {}
	local module = modules[name]
	if module == nil then
		for _, m in modules do
			if m.__shown == name then
				return m
			end
		end
	end
	return module
end

V.template_named = template

-- The template a host puts on its things: by its name, or a kind (the module's template, as a
-- Cas `Blueprint` holds it, decision 162). Its name as written comes with it.
local function attachable(name)
	local module = if type(name) == "table" and rawget(name, "__module") == true then name else template(name)
	if type(name) == "table" then
		name = rawget(name, "__shown") or name.__name
	end
	if module == nil then
		error("There's no module called `" .. tostring(name) .. "` to put on this.", 0)
	end
	if rawget(module, "__one") then
		error(
			"`"
				.. name
				.. "` is a single module, so it can't be put on this: a module the host puts on its things is a template, one for each thing. Take `single` out of `single module "
				.. name
				.. "`.",
			0
		)
	end
	return module
end

-- A new module of `module`, given `given` (inside field names and values, in turn, `count` of
-- them in all: a value may be nil) before its `init` runs.
local function made_from(module, given, count: number)
	local made = nil
	V.begin(function()
		made = V.new(module, table.unpack(given, 1, count))
	end)
	return made
end

-- A module to put on a host's thing: by its name, or a kind.
function V.attach(name, fields)
	local module = attachable(name)
	local given, count = {}, 0
	for field, value in fields or {} do
		given[count + 1], given[count + 2] = "v_" .. field, value
		count += 2
	end
	return made_from(module, given, count)
end

---------------------------------------------------------------------------------------------
-- A host reading and writing a module's fields by name (docs/host-api.md): for a Properties
-- panel, and for saving a game and loading it again.
--
-- Each module says what its fields are in `M.__about`, written by the translator: a function
-- (so the states, modules and data blocks it names are made by the time it's called) giving
-- { fields = { { key, name, kind, marks, type, hints }, … }, state = the state its own `state` is
-- of }, where `hints` (or nil) holds what a Properties panel shows beside a field (decision 163):
-- `range` ({ type, low, high }, the ends as written), `tip` and `group`.
-- A kind is as Save's (saves.luau), with { module = C.Goblin } for a module, { can = "Hittable" }
-- for an ability, "any" for a plain Array's items, and "method", "Task", "Timer", "Cooldown",
-- "Spring", "Tween" and "Random" for what only the program's own code can make. `marks` holds "p" for private, "s" for
-- static, "l" for lock and "a" for a part.
--
-- A host in Luau uses Cas's own values (`V.field_get`, `V.field_set`, …). A host in Rust goes
-- through plain tables instead (`V.host_read`, `V.host_write`, …): each value with its type
-- spelled out ({ t = "float", v = 2.5 }), since Luau can't tell 3.0 from 3 (see src/host).
-- Every write is checked against the field's type first, and nothing at all is changed when
-- it doesn't fit: the error says why, and how to put it right. Hosts may write private and
-- locked fields too: a Properties panel and loading a save both need them.
--
-- Names are shown as written: `V.host_names` (set by Cas's Rust side) holds the names written
-- for inside names, when two files of a program used the same one.

do
	local NOTHING = { t = "nothing" }

	local function shown_name(name: string): string
		local names = V.host_names
		return (names and names[name]) or name
	end

	-- Text with every inside name in it put back as written.
	local function written(text: string): string
		for inside, name in V.host_names or {} do
			local from = 1
			while true do
				local at, to = string.find(text, inside, from, true)
				if at == nil then
					break
				end
				text = string.sub(text, 1, at - 1) .. name .. string.sub(text, to + 1)
				from = at + #name
			end
		end
		return text
	end

	local function an(word: string): string
		if string.match(word, "^[AEIOUaeiou]") then
			return "an `" .. word .. "`"
		end
		return "a `" .. word .. "`"
	end

	-- A list in words: "`a`, `b` and `c`", or with `joining` ("or") instead of "and".
	local function listed(names: { string }, joining: string?): string
		local quoted = {}
		for i, n in names do
			quoted[i] = "`" .. n .. "`"
		end
		if #quoted <= 1 then
			return quoted[1] or "none"
		end
		return table.concat(quoted, ", ", 1, #quoted - 1) .. " " .. (joining or "and") .. " " .. quoted[#quoted]
	end

	local function whole(n): boolean
		return type(n) == "number" and n == math.floor(n) and math.abs(n) <= MOST
	end

	local function finite(n): boolean
		return type(n) == "number" and n == n and n ~= math.huge and n ~= -math.huge
	end

	-- The name of a state (its table), from any of its options.
	local function state_name(state): string
		for _, option in state do
			if type(option) == "table" and option.state then
				return option.state
			end
		end
		return "state"
	end

	-- A state's options a value can be in (not those holding options of their own), by path.
	local function option_paths(state, inside: string?): { string }
		local out = {}
		for _, option in ipairs(state) do
			if inside == nil or string.sub(option.path, 1, #inside + 1) == inside .. "." then
				table.insert(out, option.path)
			end
		end
		return out
	end

	-- A kind as Cas writes the type: "int", "Array(Vector3)", "Mood".
	local function kind_word(kind): string
		if type(kind) == "string" then
			return if kind == "any" then "value" else kind
		elseif kind.state then
			return shown_name(state_name(kind.state))
		elseif kind.data then
			return kind.data.shown or kind.data.word
		elseif kind.array then
			return if kind.tag == "any" then "Array" else "Array(" .. kind_word(kind.array) .. ")"
		elseif kind.grid then
			return "Grid(" .. kind_word(kind.grid) .. ")"
		elseif kind.named then
			-- A `Blueprint`: the name of a module (decision 162).
			if kind.module then
				return "Blueprint(" .. (rawget(kind.module, "__shown") or kind.module.__name) .. ")"
			elseif kind.can then
				return "Blueprint(" .. shown_name(kind.can) .. ")"
			end
			return "Blueprint"
		elseif kind.module then
			return rawget(kind.module, "__shown") or kind.module.__name
		elseif kind.can then
			return shown_name(kind.can)
		end
		return "value"
	end

	-- A value given, in words, for messages: "2.5, a `float`", "the text \"hi\"".
	local function given(p): string
		local t = p.t
		if t == "int" then
			return V.int_text(p.v) .. ", an `int`"
		elseif t == "float" then
			return (if finite(p.v) then V.float_text(p.v) else tostring(p.v)) .. ", a `float`"
		elseif t == "bigInt" then
			return tostring(p.v) .. ", a `bigInt`"
		elseif t == "string" then
			return 'the text "' .. tostring(p.v) .. '"'
		elseif t == "bool" then
			return "`" .. tostring(p.v) .. "`"
		elseif t == "option" then
			return "`" .. tostring(p.state) .. "." .. tostring(p.v) .. "`"
		elseif t == "data" then
			return an(tostring(p.name))
		elseif t == "array" then
			return "an array"
		elseif t == "grid" then
			return "a grid"
		elseif t == "module" or t == "stand_in" then
			if V.gone(p.v) then
				return "a module that was destroyed"
			end
			local meta = getmetatable(p.v)
			return an(if meta then (rawget(meta, "__shown") or meta.__name or "module") else "module")
		elseif t == "kind" then
			return "the blueprint `" .. tostring(p.v) .. "`"
		elseif t == "other" then
			return an(tostring(p.kind))
		end
		return an(tostring(t))
	end

	-- What to give instead, for messages: "a whole number, like 3".
	local function example(kind): string
		if kind == "int" then
			return "a whole number, like 3"
		elseif kind == "bigInt" then
			return "a whole number, like 3"
		elseif kind == "float" then
			return "a number, like 2.5"
		elseif kind == "bool" then
			return "`true` or `false`"
		elseif kind == "string" then
			return "text"
		elseif kind == "key" then
			return "a whole number, text or a state's option"
		elseif kind == "Vector2" then
			return "a `Vector2`, like [1, 2]"
		elseif kind == "Vector3" then
			return "a `Vector3`, like [1, 2, 3]"
		elseif kind == "Rotation" then
			return "a `Rotation`, in degrees, like [0, 90, 0]"
		elseif kind == "Colour" then
			return "a `Colour`, like [1, 0.5, 0, 1]"
		elseif type(kind) ~= "table" then
			return "a value of its type"
		elseif kind.state then
			return "one of `" .. kind_word(kind) .. "`'s options: " .. listed(option_paths(kind.state), "or")
		elseif kind.data then
			return an(kind_word(kind)) .. " with all its values: " .. listed(kind.data.names)
		elseif kind.array then
			return "an array whose items are each " .. example(kind.array)
		elseif kind.grid then
			return "a grid whose squares are each " .. example(kind.grid)
		elseif kind.named and kind.module then
			return "the name of a module built on `" .. (rawget(kind.module, "__shown") or kind.module.__name) .. "`"
		elseif kind.named and kind.can then
			return "the name of a module that can `" .. shown_name(kind.can) .. "`"
		elseif kind.named then
			return "the name of a module"
		elseif kind.module then
			return an(kind_word(kind)) .. ", or a module built on one"
		elseif kind.can then
			return "a module that can `" .. kind_word(kind) .. "`"
		end
		return "a value of its type"
	end

	local function wrong(where: string, kind, p): never
		error(where .. " is " .. an(kind_word(kind)) .. ", so it can't hold " .. given(p) .. ". Give it " .. example(kind) .. ".", 0)
	end

	local function numbers(p, count: number, where: string, kind)
		local v = p.v
		if type(v) ~= "table" or #v ~= count then
			wrong(where, kind, p)
		end
		for _, n in v do
			if not finite(n) then
				error(where .. " is " .. an(kind) .. ", and " .. tostring(n) .. " isn't a number Cas can hold. Give it ordinary numbers, like [1, 2, 3].", 0)
			end
		end
		return v
	end

	-- An option of `state` from its path, or an error saying which there are.
	local function option_of(state, path, where: string, kind)
		local name = shown_name(state_name(state))
		local option = if type(path) == "string" then rawget(state, path) else nil
		if type(option) ~= "table" or option.path == nil then
			error("`" .. name .. "` has no option `" .. tostring(path) .. "`, so " .. where .. " can't be given it. Its options are " .. listed(option_paths(state)) .. ".", 0)
		end
		if option.group then
			error("`" .. name .. "." .. path .. "` holds options of its own, and a value is always one of them, so give " .. where .. " one of " .. listed(option_paths(state, path), "or") .. ".", 0)
		end
		return option
	end

	-- The state called `name` (as written, or by its inside name), for an option in a plain
	-- Array or a key.
	local function state_called(name)
		local state = V.states[name]
		if state then
			return state
		end
		for inside, s in V.states do
			if shown_name(inside) == name then
				return s
			end
		end
		return nil
	end

	local function key_of(p, where: string)
		if p.t == "int" and whole(p.v) then
			return p.v
		elseif p.t == "string" then
			return p.v
		elseif p.t == "option" then
			local state = state_called(p.state)
			if state == nil then
				error("There's no state called `" .. tostring(p.state) .. "`, so " .. where .. " can't have the key `" .. tostring(p.state) .. "." .. tostring(p.v) .. "`.", 0)
			end
			return option_of(state, p.v, where, "key")
		end
		error(where .. " can't have " .. given(p) .. ", as a key: an array's keys are whole numbers, text or a state's options. Give it a key like 0, \"sword\" or `Gun.Pistol`.", 0)
	end

	local build

	-- A plain value from the host made into Cas's value of kind `kind`, or an error naming
	-- `where`, the place it was to go.
	function build(p, kind, where: string)
		local t = p.t
		if t == "nothing" then
			return nil
		end
		if type(kind) == "string" then
			if kind == "int" then
				if t == "float" then
					local like = if finite(p.v) then ", like " .. V.int_text(math.floor(p.v + 0.5)) else ""
					error(where .. " is an `int`, a whole number, so it can't hold " .. given(p) .. ". Give it a whole number" .. like .. ".", 0)
				elseif t == "int" then
					if not whole(p.v) then
						error(where .. " is an `int`, and " .. tostring(p.v) .. " is too big for one: an `int` holds whole numbers from -9007199254740991 to 9007199254740991. Give it a smaller number, or make the field a `bigInt`.", 0)
					end
					return p.v
				end
			elseif kind == "bigInt" then
				if t == "int" and whole(p.v) then
					return V.big(p.v)
				elseif t == "bigInt" then
					local minus, digits = string.match(tostring(p.v), "^(%-?)(%d+)$")
					if digits == nil then
						error(where .. ' is a `bigInt`, and "' .. tostring(p.v) .. '" isn\'t a whole number written in digits. Give it one like "123456789012345678901".', 0)
					end
					local big = V.big_written(digits)
					return if minus == "-" then V.big_negative(big) else big
				end
			elseif kind == "float" then
				if t == "float" or t == "int" then
					if not finite(p.v) then
						error(where .. " is a `float`, and " .. tostring(p.v) .. " isn't a number Cas can hold. Give it an ordinary number, like 2.5.", 0)
					end
					return p.v
				end
			elseif kind == "bool" then
				if t == "bool" then
					return p.v
				end
			elseif kind == "string" then
				if t == "string" then
					return p.v
				end
			elseif kind == "key" then
				return key_of(p, where)
			elseif kind == "Vector2" then
				if t == kind then
					local v = numbers(p, 2, where, kind)
					return V.v2(v[1], v[2])
				end
			elseif kind == "Vector3" or kind == "Rotation" then
				if t == kind then
					local v = numbers(p, 3, where, kind)
					return if kind == "Rotation" then V.rot(v[1], v[2], v[3]) else V.v3(v[1], v[2], v[3])
				end
			elseif kind == "Colour" then
				if t == kind then
					local v = numbers(p, 4, where, kind)
					for _, n in v do
						if n < 0 or n > 1 then
							error("A colour's numbers go from 0 to 1, and one of " .. where .. "'s is " .. V.float_text(n) .. ". Keep each between 0 and 1, like [1, 0.5, 0, 1].", 0)
						end
					end
					return V.colour(v[1], v[2], v[3], v[4])
				end
			elseif kind == "any" then
				if t == "int" or t == "string" or t == "bool" then
					return build(p, t, where)
				elseif t == "float" then
					return V.boxf(build(p, "float", where))
				elseif t == "Vector2" or t == "Vector3" or t == "Rotation" or t == "Colour" then
					return build(p, t, where)
				elseif t == "option" then
					local state = state_called(p.state)
					if state == nil then
						error("There's no state called `" .. tostring(p.state) .. "`, so " .. where .. " can't be given `" .. tostring(p.state) .. "." .. tostring(p.v) .. "`.", 0)
					end
					return option_of(state, p.v, where, kind)
				elseif t == "module" or t == "stand_in" then
					return build(p, { module = false }, where)
				end
				error(where .. " is in a plain `Array`, and a host can give one only numbers, text, `true` or `false`, vectors, rotations, colours, options and modules, not " .. given(p) .. ".", 0)
			elseif
				kind == "method"
				or kind == "Task"
				or kind == "Timer"
				or kind == "Cooldown"
				or kind == "Spring"
				or kind == "Tween"
				or kind == "Random"
			then
				if kind == "Random" then
					error(where .. " is a `Random`, a generator only the program's own code can make, so a host can't give it one. Leave it as it is: a save keeps where it's got to in its numbers.", 0)
				end
				error(where .. " is " .. an(kind) .. ", which only the program's own code can make, so a host can't give it one. Leave it as it is: a save never holds one either.", 0)
			end
			wrong(where, kind, p)
		elseif kind.state then
			if t ~= "option" then
				wrong(where, kind, p)
			end
			local name = state_name(kind.state)
			if p.state ~= name and p.state ~= shown_name(name) then
				error(where .. " holds one of `" .. shown_name(name) .. "`'s options, so it can't hold " .. given(p) .. ". Give it " .. example(kind) .. ".", 0)
			end
			return option_of(kind.state, p.v, where, kind)
		elseif kind.data then
			local shape = kind.data
			if t ~= "data" then
				wrong(where, kind, p)
			end
			if p.name ~= shape.word and p.name ~= (shape.shown or shape.word) then
				wrong(where, kind, p)
			end
			local by_name = {}
			for _, pair in p.v do
				local name = pair[1]
				if by_name[name] ~= nil then
					error(where .. " was given `" .. tostring(name) .. "` twice. Give each of its values once.", 0)
				end
				by_name[name] = pair[2]
			end
			local kinds = shape.kinds()
			local made = {}
			for i, k in shape.keys do
				local name = shape.names[i]
				local part = by_name[name]
				if part == nil then
					error(where .. " needs every value of " .. an(kind_word(kind)) .. ", and `" .. name .. "` is missing. Give it all of them: " .. listed(shape.names) .. ".", 0)
				end
				by_name[name] = nil
				made[k] = build(part, kinds[i], where .. "'s `" .. name .. "`")
			end
			local extra = next(by_name)
			if extra ~= nil then
				error(an(kind_word(kind)) .. " has no value called `" .. tostring(extra) .. "`, so " .. where .. " can't be given it. Its values are " .. listed(shape.names) .. ".", 0)
			end
			return setmetatable(made, shape)
		elseif kind.array then
			if t ~= "array" then
				wrong(where, kind, p)
			end
			local pairs = table.create(#p.v * 2)
			local used = {}
			for i, pair in p.v do
				local key = key_of(pair[1], where)
				if used[key] then
					error(where .. " was given the key " .. V.key_text(key) .. " twice. Each key is in an array once.", 0)
				end
				used[key] = true
				local item = build(pair[2], kind.array, where .. "'s item " .. V.key_text(key))
				pairs[#pairs + 1] = key
				pairs[#pairs + 1] = V.keep(item)
			end
			return V.map(pairs, kind.tag)
		elseif kind.grid then
			if t ~= "grid" then
				wrong(where, kind, p)
			end
			local w, h = p.w, p.h
			if not (whole(w) and whole(h) and w >= 0 and h >= 0) then
				error(where .. " is a grid, and its width and height are whole numbers, 0 or more.", 0)
			end
			if #p.v ~= w * h then
				error(where .. " is a grid " .. w .. " wide and " .. h .. " high, so it needs " .. w * h .. " squares, and it was given " .. #p.v .. ". Give it one for each square, row by row.", 0)
			end
			local g = V.grid(w, h, nil, kind.tag)
			for i, square in p.v do
				local x, y = (i - 1) % w, (i - 1) // w
				local v = build(square, kind.grid, where .. "'s square [" .. x .. ", " .. y .. "]")
				V.grid_set(g, x, y, v, where)
			end
			return g
		elseif kind.named then
			-- A `Blueprint`: a module's name, kept as its template (decision 162).
			if t ~= "kind" then
				wrong(where, kind, p)
			end
			local module = if type(p.v) == "string" then template(p.v) else nil
			if module == nil or rawget(module, "__module") ~= true then
				error("There's no module called `" .. tostring(p.v) .. "`, so " .. where .. " can't name it. Check its name as it's written in the program.", 0)
			end
			if rawget(module, "__one") then
				error("`" .. tostring(p.v) .. "` is a single module, used by its name, so it isn't a blueprint: " .. where .. " can't name it. Give it the name of a module made with `new`.", 0)
			end
			-- Something made from it, as far as asking what it is goes.
			local one = setmetatable({}, module)
			if (kind.module and not V.like(one, kind.module)) or (kind.can and not V.can(one, kind.can)) then
				wrong(where, kind, p)
			end
			return module
		elseif kind.module ~= nil or kind.can then
			-- A stand-in comes from Rust as a `stand_in` (0.40) or, as before, a `module`.
			if t ~= "module" and t ~= "stand_in" then
				wrong(where, kind, p)
			end
			local m = p.v
			local stand_in = type(m) == "table" and getmetatable(m)
			if V.gone(m) and stand_in and rawget(stand_in, "__stand_in") == true then
				error(where .. " can't be given a stand-in whose thing is gone (its `is_gone` says so): it counts as nothing. Give it `nothing`, or a thing still in the game.", 0)
			end
			if V.gone(m) then
				error(where .. " can't be given a module that was destroyed: it counts as nothing. Give it `nothing`, or a module still in the game.", 0)
			end
			local meta = type(m) == "table" and getmetatable(m)
			-- A host's stand-in (`V.stand_in`) is one of its library's modules too.
			if not meta or (rawget(meta, "__module") ~= true and rawget(meta, "__stand_in") ~= true) then
				error(where .. " can only be given a module Cas made, like the one `V.attach` gives back, or a host's stand-in made with `V.stand_in`.", 0)
			end
			if kind.module and not V.like(m, kind.module) then
				wrong(where, kind, p)
			elseif kind.can and not V.can(m, kind.can) then
				wrong(where, kind, p)
			end
			return m
		end
		wrong(where, kind, p)
	end

	-- A value as a plain table for the host, its type spelled out. `kind` says a number is a
	-- float where Luau can't tell (a float field).
	local plain
	function plain(x, kind, seen)
		if x == nil or x == NONE or V.gone(x) then
			return NOTHING
		end
		local ty = type(x)
		if ty == "number" then
			if kind == "float" or not whole(x) then
				return { t = "float", v = x }
			end
			return { t = "int", v = x }
		elseif ty == "string" then
			return { t = "string", v = x }
		elseif ty == "boolean" then
			return { t = "bool", v = x }
		elseif ty ~= "table" then
			return { t = "other", kind = V.kind(x), v = show(x) }
		end
		if is_option(x) then
			return { t = "option", state = shown_name(x.state), v = x.path }
		end
		if rawget(x, "__module") == true then
			-- A module's template, held as a kind: its name.
			return { t = "kind", v = rawget(x, "__shown") or x.__name }
		end
		local meta = getmetatable(x)
		if meta == float_box then
			return { t = "float", v = x.f }
		elseif meta == Big then
			return { t = "bigInt", v = V.big_text(x) }
		end
		local cas = meta and rawget(meta, "__cas")
		if cas == "Vector2" then
			return { t = cas, v = { x.x, x.y } }
		elseif cas == "Vector3" or cas == "Rotation" then
			return { t = cas, v = { x.x, x.y, x.z } }
		elseif cas == "Colour" then
			return { t = cas, v = { x.r, x.g, x.b, x.a } }
		elseif cas == "Array" or cas == "Grid" then
			seen = seen or {}
			if seen[x] then
				return { t = "other", kind = meta.word, v = "…" }
			end
			seen[x] = true
			local item = if type(kind) == "table" and (kind.array or kind.grid)
				then (kind.array or kind.grid)
				elseif meta.of == "float" then "float"
				else nil
			local out
			if cas == "Array" then
				local items = {}
				for k, v in V.each(x) do
					items[#items + 1] = { plain(k, nil, seen), plain(v, item, seen) }
				end
				out = { t = "array", v = items }
			else
				local squares = table.create(x.w * x.h)
				for i = 1, x.w * x.h do
					local v = x.cells[i]
					squares[i] = plain(if v == NONE then nil else v, item, seen)
				end
				out = { t = "grid", w = x.w, h = x.h, v = squares }
			end
			seen[x] = nil
			return out
		elseif cas == "Data" then
			local kinds = if meta.kinds then meta.kinds() else {}
			local values = table.create(#meta.keys)
			for i, k in meta.keys do
				local kind_here = kinds[i]
				if meta.floats[k] then
					kind_here = "float"
				end
				values[i] = { meta.names[i], plain(x[k], kind_here, seen) }
			end
			return { t = "data", name = meta.shown or meta.word, v = values }
		elseif meta and rawget(meta, "__module") == true then
			return { t = "module", v = x }
		elseif meta and rawget(meta, "__stand_in") == true then
			-- A host's stand-in for one of its library's modules (0.40): its module's name and
			-- the host's own handle for it, beside the stand-in itself.
			return { t = "stand_in", m = rawget(meta, "__shown"), h = stand_in_handles[x], v = x }
		end
		return { t = "other", kind = V.kind(x), v = show(x) }
	end

	-- The module `m` is, or an error: it must be one Cas made, still in the game.
	local function module_of(m)
		if type(m) == "table" and V.gone(m) then
			error("This module was destroyed, so its fields can't be read or changed. Ask whether it's still there first.", 0)
		end
		local meta = type(m) == "table" and getmetatable(m)
		if meta and rawget(meta, "__stand_in") == true then
			error("That's a stand-in for one of the host's own things (`V.stand_in`), so its fields are the host's, kept in the host's own tables: read and change them there. Cas reads and writes the fields of modules it made, like the one `V.attach` gives back.", 0)
		end
		if not meta or rawget(meta, "__module") ~= true or rawget(meta, "__static") == m then
			error("That isn't a module: a host reads and writes the fields of modules Cas made, like the one `V.attach` gives back.", 0)
		end
		return meta
	end

	-- The template called `name`, or an error.
	local function template_called(name)
		local module = if type(name) == "string" then template(name) else nil
		if module == nil or rawget(module, "__module") ~= true then
			error("There's no module called `" .. tostring(name) .. "`. Check its name as it's written in the program.", 0)
		end
		return module
	end

	-- Every single module's name as written, in the order of the names (0.40).
	local function single_names(): { string }
		local out = {}
		for _, m in V.modules or {} do
			if rawget(m, "__one") then
				table.insert(out, rawget(m, "__shown") or m.__name)
			end
		end
		table.sort(out)
		return out
	end

	-- The single module called `name`, as written (0.40), or an error saying why there's none.
	local function single_called(name)
		if type(name) ~= "string" then
			error("A single module is reached by its name, as text, like \"Game\", and this was given " .. (if name == nil then "nothing" else "a " .. type(name)) .. ".", 0)
		end
		if V.modules == nil then
			error("`" .. name .. "` can't be reached yet: single modules are made as the program starts (`start()`), before its first line runs. Ask for it after `start()`.", 0)
		end
		local module = template(name)
		if module == nil or rawget(module, "__module") ~= true then
			local names = single_names()
			if #names == 0 then
				error("There's no single module called `" .. name .. "`: the program has none. A single module is written `single module " .. name .. " { … }`.", 0)
			end
			error("There's no single module called `" .. name .. "`. Single modules: " .. listed(names) .. ".", 0)
		end
		local shown = rawget(module, "__shown") or module.__name
		if not rawget(module, "__one") then
			error("`" .. shown .. "` isn't a single module: it's a template, made with `new` as many times as the game needs, so there's no one `" .. shown .. "` to reach. Reach each copy through what holds it, and its static fields by the module's name.", 0)
		end
		local made = singles_made[module]
		if made == nil then
			error("`" .. shown .. "` isn't made yet: single modules are made as the program starts (`start()`), one after another before its first line runs, and `" .. shown .. "` comes later. Ask for it after `start()`.", 0)
		end
		if V.gone(made) then
			error("`" .. shown .. "` was destroyed, so its fields can't be read or changed.", 0)
		end
		return made
	end

	-- For a host in Rust and in Luau alike: the single module itself, a module like any other.
	function V.host_single(name)
		return single_called(name)
	end

	V.single = single_called

	function V.single_names()
		return single_names()
	end

	-- Every field of `module`, those of the modules it's built on first: each { key, name,
	-- kind, marks, type, owner }, and the state its own `state` is of.
	local function about(module)
		local chain = {}
		local at = module
		while at ~= nil do
			table.insert(chain, 1, at)
			at = rawget(at, "__parent")
		end
		local fields, seen, state = {}, {}, nil
		for _, m in chain do
			local f = rawget(m, "__about")
			if f then
				local a = f()
				for _, field in a.fields do
					if not seen[field[1]] then
						seen[field[1]] = true
						table.insert(fields, {
							key = field[1],
							name = field[2],
							kind = field[3],
							marks = field[4],
							type = field[5],
							hints = field[6],
							owner = m,
						})
					end
				end
				if a.state then
					state = a.state
				end
			end
		end
		return fields, state
	end

	-- For saving modules from Cas code (saves.luau): the same fields a host's snapshot has.
	V.module_about = about

	local function is_static(field): boolean
		return string.find(field.marks, "s", 1, true) ~= nil
	end

	-- The field called `name` of `module`: static ones when `static`, the others otherwise.
	local function field_of(module, name, static: boolean)
		local fields = about(module)
		local mine = {}
		for _, field in fields do
			if is_static(field) == static then
				if field.name == name then
					return field
				end
				table.insert(mine, field.name)
			end
		end
		local shown = rawget(module, "__shown") or module.__name
		for _, field in fields do
			if field.name == name then
				if static then
					error("`" .. name .. "` isn't a static field of `" .. shown .. "`: each " .. shown .. " has its own. Read and change it on one of them.", 0)
				end
				error("`" .. name .. "` is a static field of `" .. shown .. "`, one value shared by every copy, so it's read and changed through the template, by the module's name.", 0)
			end
		end
		if name == "state" and not static then
			error("A module's `state` is read and changed on its own, since changing it runs `exit` and `enter`: use the host's two calls for a module's state instead, one that runs them and one for loading a save, which doesn't.", 0)
		end
		local what = if static then "static field" else "field"
		if #mine == 0 then
			error("`" .. shown .. "` has no " .. what .. "s, so it has none called `" .. tostring(name) .. "`.", 0)
		end
		error("`" .. shown .. "` has no " .. what .. " called `" .. tostring(name) .. "`. Its " .. what .. "s are " .. listed(mine) .. ".", 0)
	end

	-- Where a field's value is kept: the module itself, or its owner's static table.
	local function holder(m, field)
		if is_static(field) then
			return rawget(field.owner, "__static")
		end
		return m
	end

	local function no_parts(field, shown: string)
		if string.find(field.marks, "a", 1, true) then
			error("`" .. field.name .. "` is a part of `" .. shown .. "`, made and destroyed with it, so it can't be swapped for another. Change the part's own fields instead.", 0)
		end
	end

	local function list_fields(module, holder_of, static: boolean, as_plain: boolean)
		local out = {}
		for _, field in (about(module)) do
			if is_static(field) == static then
				local value = rawget(holder_of(field), field.key)
				local hints = field.hints or {}
				local range = nil
				if hints.range then
					-- For Rust, the ends as written, with the field's type; for Luau, numbers.
					range = if as_plain then hints.range else { tonumber(hints.range[2]), tonumber(hints.range[3]) }
				end
				table.insert(out, {
					name = field.name,
					type = written(field.type),
					private = string.find(field.marks, "p", 1, true) ~= nil,
					static = static,
					lock = string.find(field.marks, "l", 1, true) ~= nil,
					part = string.find(field.marks, "a", 1, true) ~= nil,
					value = if as_plain then plain(value, field.kind) else value,
					range = range,
					tip = hints.tip,
					group = hints.group,
				})
			end
		end
		return out
	end

	-------------------------------------------------------------------------------------------
	-- For a host in Rust: plain values (src/host).

	function V.host_list(m)
		local meta = module_of(m)
		local fields = list_fields(meta, function()
			return m
		end, false, true)
		local _, state = about(meta)
		local current = nil
		if state ~= nil then
			current = plain(rawget(m, "v_state"))
		end
		return fields, current, rawget(meta, "__shown") or meta.__name
	end

	function V.host_read(m, name)
		local meta = module_of(m)
		local field = field_of(meta, name, false)
		return plain(rawget(m, field.key), field.kind)
	end

	function V.host_write(m, name, p, only_check: boolean?)
		local meta = module_of(m)
		local field = field_of(meta, name, false)
		local shown = rawget(meta, "__shown") or meta.__name
		no_parts(field, shown)
		local value = build(p, field.kind, "`" .. name .. "`")
		if not only_check then
			rawset(m, field.key, value)
		end
	end

	function V.host_statics(name)
		local module = template_called(name)
		return list_fields(module, function(field)
			return rawget(field.owner, "__static")
		end, true, true)
	end

	function V.host_read_static(name, field_name)
		local module = template_called(name)
		local field = field_of(module, field_name, true)
		return plain(rawget(holder(nil, field), field.key), field.kind)
	end

	function V.host_write_static(name, field_name, p, only_check: boolean?)
		local module = template_called(name)
		local field = field_of(module, field_name, true)
		local value = build(p, field.kind, "`" .. (rawget(module, "__shown") or name) .. "." .. field_name .. "`")
		if not only_check then
			rawset(holder(nil, field), field.key, value)
		end
	end

	-- The state option a plain value names, for module `m`'s own state.
	local function own_option(m, meta, p)
		local _, state = about(meta)
		local shown = rawget(meta, "__shown") or meta.__name
		if state == nil then
			error("`" .. shown .. "` has no state of its own, so it can't be put in an option. Give it one, written straight in the module, like `state: DoorState.Locked;`.", 0)
		end
		if p.t == "nothing" then
			error("A " .. shown .. " is always in one of its options, never in nothing. Give it " .. example({ state = state }) .. ".", 0)
		end
		return build(p, { state = state }, "`" .. shown .. "`'s state")
	end

	-- Puts module `m` in another option: as the module's own code would (`exit` and `enter`
	-- run), or, when `quiet`, as when a save is loaded (neither runs: see `V.load_state`).
	function V.host_set_state(m, p, quiet: boolean?, only_check: boolean?)
		local meta = module_of(m)
		local option = own_option(m, meta, p)
		if only_check then
			return
		end
		if quiet then
			V.load_state(m, option)
		else
			V.begin(function()
				V.set_state(m, option)
			end)
		end
	end

	-------------------------------------------------------------------------------------------
	-- For a host in Luau: Cas's own values, checked the same way (a copy of an array or grid
	-- given is kept, checked item by item).

	function V.field_list(m)
		local meta = module_of(m)
		return list_fields(meta, function()
			return m
		end, false, false)
	end

	function V.field_get(m, name)
		local meta = module_of(m)
		return rawget(m, field_of(meta, name, false).key)
	end

	function V.field_set(m, name, value)
		local meta = module_of(m)
		local field = field_of(meta, name, false)
		V.host_write(m, name, plain(value, field.kind))
	end

	function V.static_list(name)
		return list_fields(template_called(name), function(field)
			return rawget(field.owner, "__static")
		end, true, false)
	end

	function V.static_get(name, field_name)
		local field = field_of(template_called(name), field_name, true)
		return rawget(holder(nil, field), field.key)
	end

	function V.static_set(name, field_name, value)
		local field = field_of(template_called(name), field_name, true)
		V.host_write_static(name, field_name, plain(value, field.kind))
	end

	function V.state_get(m)
		module_of(m)
		return rawget(m, "v_state")
	end

	function V.state_set(m, option)
		V.host_set_state(m, plain(option))
	end

	function V.state_load(m, option)
		V.host_set_state(m, plain(option), true)
	end

	-- For a host in Rust (`Hosted::attach_with`): a module put on one of the host's things, as
	-- `V.attach` does, with starting values for its own fields, `values` a list of { name,
	-- plain value }. Each is checked as `V.host_write` checks it, every one before anything is
	-- made, so a value that doesn't fit makes nothing. They're given before `init` runs, as the
	-- host's fields are.
	function V.host_attach(name, fields, values)
		local module = attachable(name)
		local shown = rawget(module, "__shown") or module.__name
		local given, count = {}, 0
		local seen = {}
		for _, pair in values or {} do
			local field_name, p = pair[1], pair[2]
			if seen[field_name] then
				error("`" .. tostring(field_name) .. "` was given twice. Give each field one starting value.", 0)
			end
			seen[field_name] = true
			local field = field_of(module, field_name, false)
			no_parts(field, shown)
			given[count + 1], given[count + 2] = field.key, build(p, field.kind, "`" .. field_name .. "`")
			count += 2
		end
		for field, value in fields or {} do
			given[count + 1], given[count + 2] = "v_" .. field, value
			count += 2
		end
		return made_from(module, given, count)
	end

	-------------------------------------------------------------------------------------------
	-- Stable helpers for a host's own Luau (docs/host-api.md, "Stable Luau helpers"): what a
	-- host's own versions of its library's methods use to give Cas its values back. What's
	-- documented there keeps working between versions, or the changelog says what changed;
	-- tests/host_helpers.rs pins each one. The runtime's own short names (`V.v2`, `V.rot`, …)
	-- are the translator's, and may change.

	-- The numbers a helper was given, each checked: `names` says what each is for.
	local function given_numbers(helper: string, names: { string }, example: string, ...)
		local values = table.pack(...)
		for i, part in names do
			local n = values[i]
			if not finite(n) then
				local got = if n == nil then "nothing" elseif type(n) == "number" then tostring(n) elseif type(n) == "string" then "the text \"" .. n .. "\"" else "a " .. type(n)
				error("`V." .. helper .. "` takes " .. #names .. " numbers (" .. table.concat(names, ", ") .. "), and " .. part .. " was " .. got .. ". Give it ordinary numbers, like `" .. example .. "`.", 0)
			end
		end
	end

	-- A `Vector2`.
	function V.vector2(x, y)
		-- Ordinary numbers, as a host nearly always gives, are let straight through: checking
		-- them the long way made every one cost far more than the vector2 itself.
		-- `n - n == 0` holds for every ordinary number, and not for infinity or not-a-number.
		if not (type(x) == "number" and type(y) == "number" and x - x == 0 and y - y == 0) then
			given_numbers("vector2", { "x", "y" }, "V.vector2(1, 2)", x, y)
		end
		return V.v2(x, y)
	end

	-- A `Vector3`.
	function V.vector3(x, y, z)
		-- Ordinary numbers, as a host nearly always gives, are let straight through: checking
		-- them the long way made every one cost far more than the vector3 itself.
		if not (type(x) == "number" and type(y) == "number" and type(z) == "number" and x - x == 0 and y - y == 0 and z - z == 0) then
			given_numbers("vector3", { "x", "y", "z" }, "V.vector3(1, 2, 3)", x, y, z)
		end
		return V.v3(x, y, z)
	end

	-- A `Rotation`: its turns about x, y and z, in degrees.
	function V.rotation(x, y, z)
		-- Ordinary numbers, as a host nearly always gives, are let straight through: checking
		-- them the long way made every one cost far more than the rotation itself.
		if not (type(x) == "number" and type(y) == "number" and type(z) == "number" and x - x == 0 and y - y == 0 and z - z == 0) then
			given_numbers("rotation", { "x", "y", "z" }, "V.rotation(0, 90, 0)", x, y, z)
		end
		return V.rot(x, y, z)
	end

	-- A `Colour` from its web code: "#87ceeb", or "#87ceeb80" with how see-through.
	function V.web_colour(code)
		if type(code) ~= "string" then
			error("`V.web_colour` takes a colour's web code as text, like `V.web_colour(\"#87ceeb\")`, and was given " .. (if code == nil then "nothing" else "the " .. type(code) .. " " .. tostring(code)) .. ".", 0)
		end
		local digits = string.match(code, "^#(%x+)$")
		if digits == nil or (#digits ~= 6 and #digits ~= 8) then
			error("\"" .. code .. "\" isn't a colour's web code. A web code is `#` and six letters from 0 to 9 and a to f, like \"#87ceeb\", with two more for how see-through.", 0)
		end
		return V.hex(code, "The colour")
	end

	-- One of a state's options, by the state's name and the option's path, as written:
	-- V.option("Mood", "Combat.Melee").
	function V.option(state_written, path)
		local state = if type(state_written) == "string" then state_called(state_written) else nil
		if state == nil then
			error("There's no state called `" .. tostring(state_written) .. "`. Check its name as it's written in the program, like `V.option(\"Mood\", \"Calm\")`.", 0)
		end
		local name = shown_name(state_name(state))
		local option = if type(path) == "string" then rawget(state, path) else nil
		if type(option) ~= "table" or option.path == nil then
			error("`" .. name .. "` has no option `" .. tostring(path) .. "`. Its options are " .. listed(option_paths(state)) .. ", each written as its path from the state, like `V.option(\"" .. name .. "\", \"" .. (option_paths(state)[1] or "Calm") .. "\")`.", 0)
		end
		if option.group then
			error("`" .. name .. "." .. path .. "` holds options of its own, and a value is always one of them: give " .. listed(option_paths(state, path), "or") .. ".", 0)
		end
		return option
	end

	-- What a value given to a helper is, in words, for its refusals.
	local function what_given(x): string
		if x == nil then
			return "nothing"
		end
		local ty = type(x)
		if ty == "string" then
			return 'the text "' .. x .. '"'
		elseif ty == "number" then
			return "the number " .. tostring(x)
		elseif ty == "boolean" then
			return "`" .. tostring(x) .. "`"
		end
		local meta = getmetatable(x)
		local shown = meta and (rawget(meta, "__cas") or rawget(meta, "__shown"))
		if type(shown) == "string" then
			return an(shown)
		end
		return "a " .. ty
	end

	-- `V.attach_with(module, fields, values)`: `V.attach`, with starting values for the module's
	-- own fields, by name, as Cas's values ({ point = V.vector2(1, 2), distance = 3 }). Each is
	-- checked as `V.field_set` checks it, every one before anything is made; fields not given
	-- start as written. For a host's call that gives back a module of its library (a `Hit`),
	-- or puts one on a thing.
	function V.attach_with(name, fields, values)
		local module = attachable(name)
		local shown = rawget(module, "__shown") or module.__name
		if values ~= nil and type(values) ~= "table" then
			V.stop("`V.attach_with` takes the starting values as a table of fields by name, like `{ hp = 4 }`, and was given " .. what_given(values) .. ".")
		end
		-- In order of name, so the first mistake is the same every time.
		local names = {}
		for field_name in values or {} do
			if type(field_name) ~= "string" then
				V.stop("`V.attach_with` takes the starting values by their fields' names, like `{ hp = 4 }`, and was given a value for " .. what_given(field_name) .. ".")
			end
			table.insert(names, field_name)
		end
		table.sort(names)
		local given, count = {}, 0
		for _, field_name in names do
			local field = field_of(module, field_name, false)
			no_parts(field, shown)
			local value = values[field_name]
			-- Checked only: the very value given is the one the module gets.
			build(plain(value, field.kind), field.kind, "`" .. field_name .. "`")
			given[count + 1], given[count + 2] = field.key, value
			count += 2
		end
		for field, value in fields or {} do
			given[count + 1], given[count + 2] = "v_" .. field, value
			count += 2
		end
		return made_from(module, given, count)
	end

	-------------------------------------------------------------------------------------------
	-- A thing's events, sent by the host (docs/host-api.md, "Sending a thing's event"). Each
	-- module says what its own events are in `M.__events`, written by the translator: a
	-- function giving { { name, { { value's name, kind, type }, … } }, … }.

	-- Every event of `module`, those of the modules it's built on too: by name, each a list of
	-- what it carries ({ name, kind, type }); and their names, in the order written.
	local function events_of(module)
		local chain = {}
		local at = module
		while at ~= nil do
			table.insert(chain, 1, at)
			at = rawget(at, "__parent")
		end
		local events, names = {}, {}
		for _, m in chain do
			local f = rawget(m, "__events")
			if f then
				for _, e in f() do
					if events[e[1]] == nil then
						table.insert(names, e[1])
					end
					events[e[1]] = e[2]
				end
			end
		end
		return events, names
	end

	-- The module whose events `thing` sends: one of the program's modules, or a host's own
	-- stand-in for a module of its library (a table whose metatable's `__shown` names it).
	local function sender(thing, helper: string)
		if type(thing) ~= "table" then
			V.stop("`" .. helper .. "` sends an event of one of the game's things, and was given " .. what_given(thing) .. " instead. Give it the thing, like `" .. helper .. "(entity, \"Landed\")`.")
		end
		if V.gone(thing) then
			V.stop("This thing is gone, so it can't send events any more. Ask whether it's still there first.")
		end
		local meta = getmetatable(thing)
		if meta and rawget(meta, "__module") == true and rawget(meta, "__static") ~= thing then
			return meta
		end
		local shown = meta and rawget(meta, "__shown")
		local module = if type(shown) == "string" then template(shown) else nil
		if module == nil or rawget(module, "__module") ~= true then
			V.stop("`" .. helper .. "` sends an event of one of the game's things: a module Cas made, or the host's own stand-in for a module of its library, with the module's name in its metatable's `__shown`. This was " .. what_given(thing) .. ".")
		end
		return module
	end

	-- The event called `event` of `module`, and what it carries, or a plain problem.
	local function event_called(module, event, helper: string)
		local shown = rawget(module, "__shown") or module.__name
		if type(event) ~= "string" then
			V.stop("`" .. helper .. "` takes the event's name as text, like `\"Landed\"`, and was given " .. what_given(event) .. ".")
		end
		local events, names = events_of(module)
		local carries = events[event]
		if carries == nil then
			if #names == 0 then
				V.stop("`" .. shown .. "` has no events, so it has none called `" .. event .. "`. A module's events are written in it, like `event Landed();`.")
			end
			V.stop("`" .. shown .. "` has no event called `" .. event .. "`. Its events are " .. listed(names) .. ".")
		end
		return carries, shown
	end

	-- How many values an event carries, in words.
	local function values_word(n: number): string
		return if n == 0 then "no values" elseif n == 1 then "1 value" else n .. " values"
	end

	-- `event`'s values, `count` of them, refused plainly when there are too many or too few.
	local function check_count(shown: string, event: string, carries, count: number)
		if count ~= #carries then
			local wanted = {}
			for _, c in carries do
				table.insert(wanted, c[3] .. " " .. c[1])
			end
			local written = "`event " .. event .. "(" .. table.concat(wanted, ", ") .. ");`"
			V.stop("`" .. shown .. "." .. event .. "` carries " .. values_word(#carries) .. " (" .. written .. "), and was sent with " .. values_word(count) .. ". Send it with exactly what it carries.")
		end
	end

	-- Sends `thing`'s event, its values already checked: heard at once when no code of the
	-- program is running (between frames, as an event sent at the top of a file is), or as the
	-- code running ends (inside a host's call, as Cas's own `send` is).
	local function send_now(thing, event: string, values)
		if W.running > 0 then
			V.send(thing, event, table.unpack(values, 1, values.n))
			return
		end
		V.begin(function()
			V.send(thing, event, table.unpack(values, 1, values.n))
		end)
	end

	-- `V.send_from(thing, event, …)`: `thing` sends its event, as if its own code had sent it.
	-- Each value is checked against what the event carries, as `V.field_set` checks a field's.
	function V.send_from(thing, event, ...)
		local module = sender(thing, "V.send_from")
		local carries, shown = event_called(module, event, "V.send_from")
		local values = table.pack(...)
		check_count(shown, event, carries, values.n)
		for i, c in carries do
			build(plain(values[i], c[2]), c[2], "`" .. shown .. "." .. event .. "`'s `" .. c[1] .. "`")
		end
		send_now(thing, event, values)
	end

	-- For `Hosted::send` in Rust: the same, with each value a plain table (see src/host).
	function V.host_send(thing, event, list)
		local module = sender(thing, "send")
		local carries, shown = event_called(module, event, "send")
		local values = { n = #list }
		check_count(shown, event, carries, values.n)
		for i, c in carries do
			values[i] = build(list[i], c[2], "`" .. shown .. "." .. event .. "`'s `" .. c[1] .. "`")
		end
		send_now(thing, event, values)
	end

	-------------------------------------------------------------------------------------------
	-- Reading an option a host's call is given (docs/host-api.md, "Stable Luau helpers"): its
	-- path as written ("Awake.Wary") and its state's name ("Mood"), so a host never reads the
	-- runtime's own table.

	local function an_option(x, helper: string)
		if not is_option(x) then
			V.stop("`V." .. helper .. "` takes one of a state's options, as a host's call is given it, like `V." .. helper .. "(V.option(\"Mood\", \"Awake.Wary\"))`, and was given " .. what_given(x) .. ".")
		end
		return x
	end

	function V.option_path(value)
		return an_option(value, "option_path").path
	end

	function V.option_state(value)
		return shown_name(an_option(value, "option_state").state)
	end

	-------------------------------------------------------------------------------------------
	-- The host's own versions of its library's modules (`V.hosted`), checked against the
	-- library as the program starts, and the host's stand-ins for them (`V.stand_in`).
	-- Each module says what its own methods are in `M.__methods`, written by the translator:
	-- { { name, marks, { { value's name, type }, … } }, … }, marks holding "p" for private,
	-- "s" for static and "a" for async.

	-- Every method of `module`, those of the modules it's built on too: by name, each
	-- { name, marks, takes }; and their names, in the order written.
	local function methods_of(module)
		local chain = {}
		local at = module
		while at ~= nil do
			table.insert(chain, 1, at)
			at = rawget(at, "__parent")
		end
		local methods, names = {}, {}
		for _, m in chain do
			for _, method in rawget(m, "__methods") or {} do
				if methods[method[1]] == nil then
					table.insert(names, method[1])
				end
				methods[method[1]] = { name = method[1], marks = method[2], takes = method[3] }
			end
		end
		return methods, names
	end

	local function marked(thing, mark: string): boolean
		return string.find(thing.marks, mark, 1, true) ~= nil
	end

	-- Keys of a table that are text, sorted, so the first problem found is the same every time;
	-- or the problem `where` has when one isn't text.
	local function sorted_names(t, where: string)
		local names = {}
		for key in t do
			if type(key) ~= "string" then
				error(where .. " gives things by their names, as text, and one of its keys is " .. what_given(key) .. ".", 0)
			end
			table.insert(names, key)
		end
		table.sort(names)
		return names
	end

	-- What each hosted module gives, by its name as written: { shown, template, get, set,
	-- read_only, fields (whether the host gives them), field_names (those it must give) }, with
	-- `get`, `set` and `read_only` by the field's key. Made again whenever the program's modules
	-- are made: as it starts, and on each reload.
	local hosted_by = {}
	-- The metatable of each module's stand-ins, by the module's name as written.
	local stand_in_metas = {}

	-- The fields of `module` a host's stand-in gives (neither static nor parts): by name, and
	-- their names in order, those the host must give (not private) apart.
	local function stand_in_fields(module)
		local by_name, names, needed = {}, {}, {}
		for _, field in (about(module)) do
			if not is_static(field) and not string.find(field.marks, "a", 1, true) then
				by_name[field.name] = field
				table.insert(names, field.name)
				if not string.find(field.marks, "p", 1, true) then
					table.insert(needed, field.name)
				end
			end
		end
		return by_name, names, needed
	end

	-------------------------------------------------------------------------------------------
	-- Work the engine does: `async` methods answered later (0.37, docs/host-api.md). The host
	-- marks its version of an `async` method with `V.later(f)`. Each call then gets a `Pending`,
	-- a number new for each call, handed to `f` before the module and what the method takes;
	-- `f` starts the work (on the engine's worker threads, say) and gives back nothing, and the
	-- call's task waits. The host answers later with `V.finish(pending, value)` (or `Hosted::finish`
	-- from Rust), or `V.fail(pending, message)`: the answer is checked and kept, and the waiting
	-- code goes on as the next frame begins, in the order the host answered (`W.answers`, in
	-- time.luau's frame). A call Cas stops waiting for (its code stopped, its state left, its
	-- module destroyed, `quit`) is told to the host through `V.take_cancelled()`, once.

	-- A host's function marked with `V.later`: { f = the function }.
	local Later = { __name = "Later" }

	-- `V.later(f)`: `f` answers its `async` method later.
	function V.later(f)
		if type(f) ~= "function" then
			V.stop("`V.later` takes the host's version of an `async` method, a function given the call's `Pending` first, then the module and what the method takes, like `findPath = V.later(function(pending, self, from, to) engine.find_path(pending, from, to) end)`, and was given " .. what_given(f) .. ".")
		end
		return table.freeze(setmetatable({ f = f }, Later))
	end

	local function later_of(x)
		if type(x) == "table" and getmetatable(x) == Later then
			return x.f
		end
		return nil
	end

	-- Each call waiting for its answer, by its `Pending`: { kind = "host", id, task, method
	-- ({ call, as shown (`World.findPath`), and gives, its kind, or nil when it gives nothing
	-- back }), chunk and at (where it was called), and, once answered, value or failed }.
	local waits = {}
	local last_pending = 0
	-- The calls the host should drop, in the order Cas stopped waiting for them.
	local cancelled = {}

	-- What `module`'s method called `name` gives back, as a kind: from the module it's written
	-- in, or one it's built on.
	local function gives_of(module, name: string)
		local at = module
		while at ~= nil do
			local f = rawget(at, "__gives")
			if f then
				local kind = f()[name]
				if kind ~= nil then
					return kind
				end
			end
			at = rawget(at, "__parent")
		end
		return nil
	end

	-- Cas stopped waiting for `w` (its task was stopped): the host is told, once.
	function W.host_dropped(w)
		if waits[w.id] == w then
			waits[w.id] = nil
			W.host_waits -= 1
			table.insert(cancelled, w.id)
		end
	end

	-- Where the call was made, for a problem with its answer when no code awaits it: from the
	-- code that started the call's task, still where it called while the call starts. The
	-- piece of the program's name and the line, kept apart so no text is made for each call.
	-- Each piece of code's name as Luau has it, and the program's name for it (or false for
	-- the runtime's own), worked out once.
	local chunk_of = {}

	local function call_place(t): (string?, number?)
		local parent = t.parent
		local co = if parent ~= nil then rawget(parent, "co") else nil
		co = co or V.main_thread
		if co == nil then
			return nil, nil
		end
		for level = 0, 16 do
			local source = debug.info(co, level, "s")
			if source == nil then
				return nil, nil
			end
			local chunk = chunk_of[source]
			if chunk == nil then
				chunk = V.chunk(source) or false
				chunk_of[source] = chunk
			end
			if chunk then
				return chunk, debug.info(co, level, "l")
			end
		end
		return nil, nil
	end

	-- The place a call was made, as a problem's message starts: "program:12: ".
	local function place(w): string
		if w.chunk == nil then
			return ""
		end
		return w.chunk .. ":" .. w.at .. ": "
	end

	-- The host's function `f`, marked with `V.later`, as the `async` method `call` (as shown)
	-- giving back `gives`. It runs as the first thing its call's task does (`V.go`): once the
	-- host has started the work, it gives back `W.LATER`, and the task waits for the answer
	-- without a coroutine of its own (work.luau's `run`).
	local function later_method(call: string, gives, f)
		local LATER = W.LATER
		-- What every call of it shares.
		local method = { call = call, gives = gives }
		return function(self, ...)
			local t = W.current
			if t == nil then
				V.stop("`" .. call .. "` waits for the host's answer, so only code that can wait can call it here. Call it from an `async` method.")
			end
			last_pending += 1
			local id = last_pending
			local chunk, at = call_place(t)
			local w = { kind = "host", id = id, task = t, method = method, chunk = chunk, at = at }
			waits[id] = w
			W.host_waits += 1
			local ok, err = pcall(f, id, self, ...)
			if not ok then
				-- The host's function went wrong: the call stops, and the host drops it. Its
				-- message names the line that called, as `V.stop` would from a method answered at
				-- once.
				W.host_dropped(w)
				if type(err) == "string" and not string.match(err, "^program%d*:%d+: ") then
					err = place(w) .. err
				end
				error(err, 0)
			end
			if waits[id] ~= w then
				-- Answered while it started: no wait, as a method answered at once.
				if w.failed then
					error(place(w) .. w.failed, 0)
				end
				return w.value
			end
			t.waiting = w
			return LATER
		end
	end

	-- Whether the code waiting for the call's task `t` stands still now: its module, or the
	-- module of code awaiting it, is held.
	local function held_now(t): boolean
		local held = W.held
		if next(held) == nil then
			return false
		end
		if t.module and held[t.module] then
			return true
		end
		for _, a in t.awaiters or {} do
			local waiting = a.task
			if waiting and waiting.waiting == a and waiting.module and held[waiting.module] then
				return true
			end
		end
		return false
	end

	-- Whether code awaits `t` now.
	local function awaited(t): boolean
		for _, a in t.awaiters or {} do
			if a.task and a.task.waiting == a then
				return true
			end
		end
		return false
	end

	-- As a frame begins: each call answered since the last frame finishes, in the order the
	-- host answered, and the code waiting for it goes on. One whose code stands still (`hold`)
	-- is kept until it's let go. A failure, or an answer that didn't fit, is a problem in the
	-- code awaiting the call, on its line (work.luau's `hand_on`); when no code awaits it, it's
	-- shown at the line that called.
	function W.go_on_answered()
		local list = W.answers
		W.answers = {}
		for _, w in list do
			local t = w.task
			if t.waiting ~= w then
				continue
			end
			if held_now(t) then
				table.insert(W.answers, w)
				continue
			end
			t.waiting = nil
			local failed = w.failed
			if failed == nil then
				W.finish(t, w.value)
			elseif awaited(t) then
				t.failed = failed
				t.host_failed = true
				W.finish(t, nil)
			else
				W.finish(t, nil)
				local text = place(w) .. failed
				if V.strict then
					error(text, 0)
				end
				V.report(text)
			end
			W.drain()
		end
	end

	-- Takes the answer: `value` already made into Cas's value, or `failed`, a message.
	local function take(id, value, failed: string?): boolean
		local w = if type(id) == "number" then waits[id] else nil
		if w == nil then
			-- Cancelled, answered already, or never made: races with the engine's threads are
			-- normal, so it's quietly passed over.
			return false
		end
		waits[id] = nil
		W.host_waits -= 1
		w.value = value
		w.failed = failed
		-- Answered while it starts, the call takes the answer itself (`later_method`).
		if w.task.waiting == w then
			table.insert(W.answers, w)
		end
		return true
	end

	local function answer_where(w): string
		return "`" .. w.method.call .. "`'s answer"
	end

	local FROM_HOST = " The answer came from the host (the engine), so it's put right there."

	-- An answer that doesn't fit what the method gives back, in words.
	local function misfit(w, p): string
		if w.method.gives == nil then
			return "`" .. w.method.call .. "` gives nothing back, so the host finishes it with nothing, and it was given " .. given(p) .. "." .. FROM_HOST
		end
		-- In `Fields::set`'s words, as an answer from Rust gets them.
		local built, message = pcall(build, p, w.method.gives, answer_where(w))
		if built then
			built, message = pcall(wrong, answer_where(w), w.method.gives, p)
		end
		return tostring(message) .. FROM_HOST
	end

	-- Whether `x`, one of Cas's values, is clearly of kind `kind`: what it is, not what's inside
	-- (Cas trusts the host there, as it does for what its methods give back).
	local function fits(x, kind): boolean
		if x == nil then
			return true
		end
		local tx = type(x)
		local meta = if tx == "table" then getmetatable(x) else nil
		local cas = if meta then rawget(meta, "__cas") else nil
		if type(kind) == "string" then
			if kind == "int" then
				return whole(x)
			elseif kind == "float" then
				return tx == "number" or meta == float_box
			elseif kind == "bigInt" then
				return whole(x) or meta == Big
			elseif kind == "bool" then
				return tx == "boolean"
			elseif kind == "string" then
				return tx == "string"
			elseif kind == "key" then
				return whole(x) or tx == "string" or is_option(x)
			elseif kind == "Vector2" or kind == "Vector3" or kind == "Rotation" or kind == "Colour" then
				return cas == kind
			end
			return true
		elseif kind.state then
			return is_option(x) and rawget(kind.state, x.path) == x
		elseif kind.data then
			return meta == kind.data
		elseif kind.array then
			return cas == "Array"
		elseif kind.grid then
			return cas == "Grid"
		elseif kind.named then
			return tx == "table" and rawget(x, "__module") == true
		elseif kind.module then
			return tx == "table" and not V.gone(x) and V.like(x, kind.module)
		elseif kind.can then
			return tx == "table" and not V.gone(x) and V.can(x, kind.can)
		end
		return true
	end

	-- `V.finish(pending, value)`: the host's answer, as one of Cas's values. Whether Cas was
	-- waiting for it.
	function V.finish(id, value)
		local w = if type(id) == "number" then waits[id] else nil
		if w == nil then
			return false
		end
		if (w.method.gives == nil and value ~= nil) or (w.method.gives ~= nil and not fits(value, w.method.gives)) then
			return take(id, nil, misfit(w, plain(value, w.method.gives)))
		end
		return take(id, value, nil)
	end

	-- For `Hosted::finish` in Rust: the same, with the value a plain table (see src/host), made
	-- into Cas's value as `Fields::set` makes one.
	function V.host_finish(id, p)
		local w = if type(id) == "number" then waits[id] else nil
		if w == nil then
			return false
		end
		if w.method.gives == nil then
			if p.t ~= "nothing" then
				return take(id, nil, misfit(w, p))
			end
			return take(id, nil, nil)
		end
		local ok, value = pcall(build, p, w.method.gives, answer_where(w))
		if not ok then
			return take(id, nil, tostring(value) .. FROM_HOST)
		end
		return take(id, value, nil)
	end

	-- `V.fail(pending, message)`: the work couldn't be done. The message is shown as a problem
	-- on the line of the code waiting for it, as Cas's own are: write it as they are, saying
	-- what's wrong and how to put it right.
	function V.fail(id, message)
		if type(message) ~= "string" then
			V.stop("`V.fail` takes the call's `Pending` and the message to show, as text, like `V.fail(pending, \"There's no way from here to there: the target is inside a wall.\")`, and was given " .. what_given(message) .. " as the message.")
		end
		local w = if type(id) == "number" then waits[id] else nil
		if w == nil then
			return false
		end
		return take(id, nil, "`" .. w.method.call .. "` couldn't finish: " .. message)
	end

	-- `V.take_cancelled()`: the calls Cas stopped waiting for since this was last asked, by
	-- their `Pending`, in the order it stopped, so the host can drop their work. After `quit`,
	-- every call still waiting.
	function V.take_cancelled()
		if W.quit then
			local ids = {}
			for id in waits do
				table.insert(ids, id)
			end
			table.sort(ids)
			for _, id in ids do
				W.host_dropped(waits[id])
			end
		end
		local list = cancelled
		cancelled = {}
		return list
	end

	-- Whether Cas is waiting for the host's answer to this call.
	function V.is_waiting(id): boolean
		return type(id) == "number" and waits[id] ~= nil
	end

	local function check_methods(module, shown: string, given)
		local methods, names = methods_of(module)
		for _, key in sorted_names(given, "`V.hosted." .. shown .. "`") do
			local f = given[key]
			if key == "fields" and type(f) ~= "function" then
				continue
			end
			if methods[key] == nil then
				if #names == 0 then
					error("`" .. shown .. "` has no methods, so `V.hosted." .. shown .. "` can't give `" .. key .. "`. A module's methods are written in it, like `method move(Vector2 by) { }`.", 0)
				end
				error("`" .. shown .. "` has no method called `" .. key .. "`, so `V.hosted." .. shown .. "` can't give it. Its methods are " .. listed(names) .. ".", 0)
			end
			if later_of(f) ~= nil then
				if not marked(methods[key], "a") then
					error("`V.hosted." .. shown .. "." .. key .. "` is answered later (`V.later`), and only an `async` method can be, since the game's code waits for it with `await`. Write it `async method` in the library's `" .. shown .. "`, or give a function that answers at once: `" .. key .. " = function(self, …) … end`.", 0)
				end
			elseif type(f) ~= "function" then
				error("`V.hosted." .. shown .. "." .. key .. "` is the host's version of the method, a function given the module and what the method takes, like `" .. key .. " = function(self, …) … end`, and it was " .. what_given(f) .. ".", 0)
			end
		end
		for _, name in names do
			if given[name] == nil and not marked(methods[name], "p") then
				error("`V.hosted." .. shown .. "` doesn't give `" .. name .. "`, which the library's `" .. shown .. "` has. Give the host's version of every one of its methods: `" .. name .. " = function(self, …) … end`.", 0)
			end
		end
		for _, name in names do
			local f = given[name]
			if type(f) == "function" then
				module["v_" .. name] = f
			else
				local later = later_of(f)
				if later ~= nil then
					module["v_" .. name] = later_method(shown .. "." .. name, gives_of(module, name), later)
				end
			end
		end
	end

	local function check_fields(module, shown: string, given, entry)
		local by_name, names, needed = stand_in_fields(module)
		local where = "`V.hosted." .. shown .. ".fields`"
		for _, name in sorted_names(given, where) do
			local field = by_name[name]
			if field == nil then
				if #names == 0 then
					error("`" .. shown .. "` has no fields, so " .. where .. " can't give `" .. name .. "`. A module's fields are written straight in it, like `int hp: 10;`.", 0)
				end
				error("`" .. shown .. "` has no field called `" .. name .. "`, so " .. where .. " can't give it. Its fields are " .. listed(names) .. ".", 0)
			end
			local locked = string.find(field.marks, "l", 1, true) ~= nil
			local pair = given[name]
			local example = "`" .. name .. " = { get = function(self) … end" .. (if locked then "" else ", set = function(self, value) … end") .. " }`"
			if type(pair) ~= "table" or type(pair.get) ~= "function" or (pair.set ~= nil and type(pair.set) ~= "function") then
				error("`V.hosted." .. shown .. ".fields." .. name .. "` gives the field's `get`" .. (if locked then "" else " and `set`") .. ", each a function: " .. example .. ".", 0)
			end
			for key in pair do
				if key ~= "get" and key ~= "set" then
					error("`V.hosted." .. shown .. ".fields." .. name .. "` gives only `get` and `set`, and `" .. tostring(key) .. "` isn't either: " .. example .. ".", 0)
				end
			end
			if locked and pair.set ~= nil then
				error("`" .. shown .. "." .. name .. "` is written `lock` in the library, so game code only reads it, and `V.hosted." .. shown .. ".fields." .. name .. "` can't give it a `set`. Leave its `set` out.", 0)
			end
			if not locked and pair.set == nil then
				error("`V.hosted." .. shown .. ".fields." .. name .. "` gives only `get`, so `" .. name .. "` could only be read, but the library lets game code set it. Write it `lock` in `" .. shown .. "` (`lock " .. written(field.type) .. " " .. name .. ": …;`), or give it a `set` too.", 0)
			end
			entry.get[field.key] = pair.get
			if pair.set ~= nil then
				entry.set[field.key] = pair.set
			else
				entry.read_only[field.key] = name
			end
		end
		for _, name in needed do
			if given[name] == nil then
				local locked = string.find(by_name[name].marks, "l", 1, true) ~= nil
				error(where .. " doesn't give `" .. name .. "`, which the library's `" .. shown .. "` has. Give every one of its fields: `" .. name .. " = { get = function(self) … end" .. (if locked then "" else ", set = function(self, value) … end") .. " }`.", 0)
			end
		end
	end

	-- Checks `V.hosted` against the program's modules and fills in the host's methods, as the
	-- program starts (and on each reload). Anything given that the library doesn't have, or
	-- that it has and isn't given, is a plain problem naming it.
	function V.fill_hosted(modules)
		table.clear(hosted_by)
		local hosted = V.hosted
		if hosted == nil then
			return
		end
		if type(hosted) ~= "table" then
			error("`V.hosted` holds the host's own versions of its library's modules, by name, like `V.hosted = { Entity = { … } }`, and it was " .. what_given(hosted) .. ".", 0)
		end
		for _, name in sorted_names(hosted, "`V.hosted`") do
			local module = modules[name]
			if module == nil then
				for _, m in modules do
					if m.__shown == name then
						module = m
						break
					end
				end
			end
			if module == nil then
				-- A module the host's library writes that the program never loaded (nothing
				-- imports it): nothing can call it, so it's passed over.
				local library = V.host_modules
				if library ~= nil and library[name] == true then
					continue
				end
				error("`V.hosted` gives `" .. name .. "`, and the program has no module called that. Check its name as it's written in the library.", 0)
			end
			local shown = rawget(module, "__shown") or module.__name
			local given = hosted[name]
			if type(given) ~= "table" then
				error("`V.hosted." .. shown .. "` holds the host's versions of `" .. shown .. "`'s methods, by name, with its fields under `fields`, like `{ fields = { … }, move = function(self, by) … end }`, and it was " .. what_given(given) .. ".", 0)
			end
			check_methods(module, shown, given)
			local entry = { shown = shown, template = module, get = {}, set = {}, read_only = {}, fields = false }
			local fields = given.fields
			if fields ~= nil and type(fields) ~= "function" then
				if type(fields) ~= "table" then
					error("`V.hosted." .. shown .. ".fields` holds each field's `get` and `set`, by the field's name, like `{ hp = { get = function(self) … end, set = function(self, value) … end } }`, and it was " .. what_given(fields) .. ".", 0)
				end
				check_fields(module, shown, fields, entry)
				entry.fields = true
			end
			local _, _, needed = stand_in_fields(module)
			entry.needed = needed
			hosted_by[shown] = entry
			local meta = stand_in_metas[shown]
			if meta then
				meta.__parent = module
			end
		end
	end

	-- What a stand-in's metatable is told to do when `stand_ins` for the module called `shown`.
	local gone_of = setmetatable({}, { __mode = "k" })
	local function stand_in_meta(entry)
		local shown = entry.shown
		local meta = stand_in_metas[shown]
		if meta ~= nil then
			return meta
		end
		meta = { __shown = shown, __stand_in = true, __parent = entry.template }
		-- Fields are looked for first: reading one is by far the most common thing asked.
		meta.__index = function(e, key)
			local now = hosted_by[shown]
			if now ~= nil then
				local get = now.get[key]
				if get ~= nil then
					return get(e)
				end
			end
			if key == "__gone" then
				local f = gone_of[e]
				return f ~= nil and f(e) == true
			end
			if now == nil then
				return nil
			end
			return now.template[key]
		end
		meta.__newindex = function(e, key, value)
			local now = hosted_by[shown]
			local put = now and now.set[key]
			if put ~= nil then
				put(e, value)
				return
			end
			local name = now and now.read_only[key]
			if name ~= nil then
				V.stop("`" .. name .. "` of " .. an(shown) .. " can only be read: the host keeps it, so game code reads it but never sets it.")
			end
			rawset(e, key, value)
		end
		stand_in_metas[shown] = meta
		return meta
	end

	-- `V.stand_in(module, is_gone)`: a new stand-in for one of the host's things, as a module
	-- of its library (`"Entity"`): its fields and methods are those `V.hosted` gives for it.
	-- `is_gone(stand_in)`, if given, says whether the thing is gone, so it counts as nothing.
	function V.stand_in(name, is_gone, handle)
		if type(name) ~= "string" then
			V.stop("`V.stand_in` takes the name of a module of the host's library, as text, like `V.stand_in(\"Entity\")`, and was given " .. what_given(name) .. ".")
		end
		if is_gone ~= nil and type(is_gone) ~= "function" then
			V.stop("`V.stand_in`'s second value says whether the thing is gone: a function given the stand-in, like `V.stand_in(\"" .. name .. "\", function(e) return not engine.exists(ids[e]) end)`, and it was " .. what_given(is_gone) .. ".")
		end
		if handle ~= nil and not ((type(handle) == "number" and handle == handle and handle ~= math.huge and handle ~= -math.huge) or type(handle) == "string") then
			V.stop("`V.stand_in`'s third value is the host's own handle for the thing, which Cas keeps and hands back to the host beside the stand-in: a number or text, like `V.stand_in(\"" .. name .. "\", gone, 42)`, and it was " .. what_given(handle) .. ".")
		end
		if V.modules == nil then
			V.stop("`V.stand_in` works once the program has started (`start()`), since the library's modules are made then.")
		end
		local entry = hosted_by[name]
		if entry == nil then
			local module = template(name)
			if module ~= nil then
				entry = hosted_by[rawget(module, "__shown") or module.__name]
			end
			if entry == nil then
				if module == nil then
					V.stop("There's no module called `" .. name .. "` for `V.stand_in` to stand in for. Check its name as it's written in the library.")
				end
				V.stop("`V.stand_in` makes stand-ins for a module the host gives in `V.hosted`, and it gives no `" .. name .. "`. Give its methods and fields there first: `V.hosted = { " .. name .. " = { fields = { … }, … } }`.")
			end
		end
		if not entry.fields and #entry.needed > 0 then
			V.stop("`" .. entry.shown .. "` has fields (" .. listed(entry.needed) .. "), and a stand-in's fields come from the host: give them in `V.hosted." .. entry.shown .. ".fields`, each `{ get = …, set = … }`.")
		end
		local e = setmetatable({}, stand_in_meta(entry))
		if is_gone ~= nil then
			gone_of[e] = is_gone
		end
		if handle ~= nil then
			stand_in_handles[e] = handle
		end
		return e
	end

	-- `V.stand_in_handle(thing)` (0.40): the handle the host gave `V.stand_in` for it, or nil.
	function V.stand_in_handle(thing)
		local meta = type(thing) == "table" and getmetatable(thing)
		if not meta or rawget(meta, "__stand_in") ~= true then
			V.stop("`V.stand_in_handle` takes one of the host's stand-ins, made with `V.stand_in`, and was given " .. what_given(thing) .. ".")
		end
		return stand_in_handles[thing]
	end

	-------------------------------------------------------------------------------------------
	-- Links made by the host (`Hosted::link` in Rust), as `link` written in the receiver's code:
	-- checked first, kept through a reload while they still fit, and gone with either end.

	-- Each by its number: { source, name (the event), target, method (its name as written),
	-- added (false when it was linked already, by the code or the host) }.
	local host_links = {}
	local last_link = 0

	-- The module (or the template a host's stand-in stands for) whose events or methods
	-- `thing` has, or a plain problem. `role` names it: "the one sending", "the one hearing".
	local function linked_module(thing, role: string)
		if type(thing) ~= "table" then
			error("A link joins two of the game's things, and " .. role .. " was " .. what_given(thing) .. ". Give it a module Cas made, or a host's stand-in.", 0)
		end
		if V.gone(thing) then
			error("A link joins two of the game's things, and " .. role .. " is gone. Ask whether it's still there first.", 0)
		end
		local meta = getmetatable(thing)
		if meta and rawget(meta, "__module") == true and rawget(meta, "__static") ~= thing then
			return meta
		end
		local shown = meta and rawget(meta, "__shown")
		local module = if type(shown) == "string" then template(shown) else nil
		if module == nil or rawget(module, "__module") ~= true then
			error("A link joins two of the game's things, and " .. role .. " was " .. what_given(thing) .. ": give it a module Cas made, or a host's stand-in for a module of its library.", 0)
		end
		return module
	end

	-- Types in words: "nothing", "an `Entity`", "an `int` and a `string`".
	local function types_in_words(types: { string }): string
		if #types == 0 then
			return "nothing"
		end
		local words = {}
		for i, t in types do
			words[i] = an(written(t))
		end
		if #words == 1 then
			return words[1]
		end
		return table.concat(words, ", ", 1, #words - 1) .. " and " .. words[#words]
	end

	-- Why `target_module`'s method can't hear `source_module`'s event, or nothing, and the method.
	local function link_problem(source_module, event: string, target_module, method: string)
		local source_shown = rawget(source_module, "__shown") or source_module.__name
		local target_shown = rawget(target_module, "__shown") or target_module.__name
		local events, event_names = events_of(source_module)
		local carries = events[event]
		if carries == nil then
			if #event_names == 0 then
				return "`" .. source_shown .. "` has no events, so it has none called `" .. event .. "`. A module's events are written in it, like `event Landed();`."
			end
			return "`" .. source_shown .. "` has no event called `" .. event .. "`. Its events are " .. listed(event_names) .. "."
		end
		local methods, all_names = methods_of(target_module)
		local names = {}
		for _, name in all_names do
			if not marked(methods[name], "s") then
				table.insert(names, name)
			end
		end
		local m = methods[method]
		if m == nil or marked(m, "s") then
			if #names == 0 then
				return "`" .. target_shown .. "` has no methods, so it has none called `" .. method .. "` to hear `" .. event .. "`. A module's methods are written in it, like `method open() { … }`."
			end
			return "`" .. target_shown .. "` has no method called `" .. method .. "`. Its methods are " .. listed(names) .. "."
		end
		local same = #m.takes == #carries
		for i, c in carries do
			if not same or m.takes[i][2] ~= c[3] then
				same = false
				break
			end
		end
		if not same then
			local sends, takes, head = {}, {}, {}
			for i, c in carries do
				sends[i] = c[3]
				head[i] = written(c[3]) .. " " .. c[1]
			end
			for i, t in m.takes do
				takes[i] = t[2]
			end
			return "`" .. target_shown .. "." .. method .. "` takes " .. types_in_words(takes) .. ", but `" .. event .. "` carries " .. types_in_words(sends) .. ": write `method " .. method .. "(" .. table.concat(head, ", ") .. ")`."
		end
		return nil, m
	end

	-- The links of `source`'s event `name`, as events.luau keeps them, in order (its list also
	-- holds a count by name, which this leaves out).
	local function link_list(source, name: string)
		local by = rawget(source, "__events")
		local list = by and by[name]
		if list == nil then
			return {}
		end
		return table.move(list, 1, #list, 1, {})
	end

	-- Forgets host links whose ends are gone: their links went with them.
	local function sweep()
		for id, l in host_links do
			if V.gone(l.source) or V.gone(l.target) then
				host_links[id] = nil
			end
		end
	end

	-- For `Hosted::link`: links `source`'s event to `target`'s method, as `link` written in the
	-- receiver's code does, and gives back the link's number.
	function V.host_link(source, event, target, method)
		local source_module = linked_module(source, "the one sending the event")
		local target_module = linked_module(target, "the one hearing it")
		local problem, m = link_problem(source_module, event, target_module, method)
		if problem ~= nil then
			error(problem, 0)
		end
		local key = "v_" .. method
		local already = false
		for _, l in link_list(source, event) do
			if l.target == target and l.method == key and not l.cut then
				already = true
			end
		end
		V.link(source, event, target, key, marked(m, "a"))
		sweep()
		last_link += 1
		host_links[last_link] = { source = source, name = event, target = target, method = method, added = not already }
		return last_link
	end

	-- For `Hosted::unlink`: cuts a link the host made, if it's still there. Whether it was: not
	-- when one of its ends is gone, the code cut it already, or it was the code's to begin with.
	function V.host_unlink(id)
		local l = host_links[id]
		if l == nil then
			return false
		end
		host_links[id] = nil
		if not l.added or V.gone(l.source) or V.gone(l.target) then
			return false
		end
		local key = "v_" .. l.method
		for _, link in link_list(l.source, l.name) do
			if link.target == l.target and link.method == key and not link.cut then
				V.unlink(l.source, l.name, l.target, key)
				return true
			end
		end
		return false
	end

	-- After a reload: each host link whose event and method still fit is kept (an `async` mark
	-- changed is taken up); the others are cut, each with why, in `V.host_link`'s words.
	function V.host_links_check()
		sweep()
		local ids = {}
		for id in host_links do
			table.insert(ids, id)
		end
		table.sort(ids)
		local dropped = {}
		for _, id in ids do
			local l = host_links[id]
			local key = "v_" .. l.method
			local ok, problem, m = pcall(function()
				return link_problem(linked_module(l.source, "the one sending the event"), l.name, linked_module(l.target, "the one hearing it"), l.method)
			end)
			if not ok then
				m, problem = nil, problem
			end
			if problem ~= nil then
				host_links[id] = nil
				if l.added then
					V.unlink(l.source, l.name, l.target, key)
				end
				table.insert(dropped, { id = id, message = problem })
			else
				for _, link in link_list(l.source, l.name) do
					if link.target == l.target and link.method == key then
						link.async = marked(m, "a")
					end
				end
			end
		end
		return dropped
	end
end
