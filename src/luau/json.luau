---------------------------------------------------------------------------------------------
-- Json (0.36, decision 203): Cas values turned into JSON text, `Json.write(value)`, and
-- back, `Json.read(text)`, as the type of the place it goes.
--
-- It shares Save's reading of JSON and its way of making a module quietly (saves.luau's
-- SAVING), but writes for people and other programs rather than for Cas alone: vectors as
-- {"x": …, "y": …}, colours as {"r": …, "g": …, "b": …, "a": …}, options as their path
-- ("Calm", "Awake.Wary"), arrays as lists (or objects, when their keys aren't 0, 1, 2 …),
-- grids as lists of rows, and modules as objects of their public fields, with "state" for
-- their own state and their parts inside.
--
-- Reading never stops the code. Text that isn't JSON, or doesn't fit the type, gives nothing
-- (and changes nothing, read into a module) with a warning (V.warn, work.luau) naming the
-- first thing wrong and where (`items[2].price`). A name the type doesn't have is passed
-- over quietly, as web data often has more than a game needs; one it has that the text
-- leaves out keeps its starting value (nothing, in a data block).

do
	local parse, JNULL, LIST, OBJECT = SAVING.parse, SAVING.JNULL, SAVING.LIST, SAVING.OBJECT
	local json_text, shape_kinds, whole = SAVING.json_text, SAVING.shape_kinds, SAVING.whole
	local kept_as, fields_of, shown_of = SAVING.kept_as, SAVING.fields_of, SAVING.shown_of
	local made_from, put_back = SAVING.made_from, SAVING.put_back

	local MOST = 9007199254740991

	-------------------------------------------------------------------------------------------
	-- Writing

	local function float_text(x: number): string
		if x ~= x or x == math.huge or x == -math.huge then
			stop(
				"A number too big to write down ("
					.. tostring(x)
					.. ") can't be written as JSON. Keep numbers within reach, like with `Maths.clamp`."
			)
		end
		if x == 0 then
			return "0.0"
		end
		-- The shortest that reads back as the very same number.
		local s = string.format("%.15g", x)
		if tonumber(s) ~= x then
			s = string.format("%.16g", x)
			if tonumber(s) ~= x then
				s = string.format("%.17g", x)
			end
		end
		if not string.find(s, "[%.eni]") then
			s ..= ".0"
		end
		return s
	end

	local function int_text(x: number): string
		if x ~= x or x == math.huge or x == -math.huge then
			return float_text(x)
		end
		return V.int_text(x)
	end

	local function option_name(option): string
		return option.state .. "." .. option.path
	end

	-- An array's key as an object's name: whole numbers as their digits, options as their
	-- state and path ("Mood.Calm"), text as it is.
	local function key_name(k): string
		if type(k) == "number" then
			return V.int_text(k)
		elseif type(k) == "string" then
			return k
		elseif V.is_module(k) then
			stop(
				"A module used as a key ("
					.. V.show_any(k)
					.. ") can't be written as JSON: JSON holds values, and a module as a key is the living thing itself. Key it by something that can be written instead, like the module's name: `loot[goblin.name]`."
			)
		end
		return option_name(k)
	end

	local encode
	local encode_module

	local function put(out, text: string)
		out[#out + 1] = text
	end

	function encode(x, kind, out)
		if x == nil or x == V.NONE or V.gone(x) then
			put(out, "null")
			return
		end
		if type(kind) == "string" then
			if kind == "int" then
				put(out, int_text(x))
			elseif kind == "float" then
				put(out, float_text(x))
			elseif kind == "bigInt" then
				put(out, json_text(V.big_text(x)))
			elseif kind == "bool" then
				put(out, if x then "true" else "false")
			elseif kind == "string" then
				put(out, json_text(x))
			elseif kind == "key" then
				if type(x) == "number" then
					put(out, int_text(x))
				else
					put(out, json_text(key_name(x)))
				end
			elseif kind == "Vector2" then
				put(out, '{"x":' .. float_text(x.x) .. ',"y":' .. float_text(x.y) .. "}")
			elseif kind == "Vector3" or kind == "Rotation" then
				put(out, '{"x":' .. float_text(x.x) .. ',"y":' .. float_text(x.y) .. ',"z":' .. float_text(x.z) .. "}")
			elseif kind == "Colour" then
				put(
					out,
					'{"r":'
						.. float_text(x.r)
						.. ',"g":'
						.. float_text(x.g)
						.. ',"b":'
						.. float_text(x.b)
						.. ',"a":'
						.. float_text(x.a)
						.. "}"
				)
			elseif kind == "Random" then
				put(out, int_text(x.state))
			else
				stop("This value can't be written as JSON: only numbers, text, true and false, vectors, rotations, colours, options, blueprints, data blocks, modules, and arrays and grids of them can.")
			end
		elseif kind.state then
			put(out, json_text(x.path))
		elseif kind.named then
			put(out, json_text(shown_of(x)))
		elseif kind.module ~= nil or kind.can then
			encode_module(x, out)
		elseif kind.data then
			local shape = getmetatable(x)
			local kinds = shape_kinds(shape)
			put(out, "{")
			for i, k in shape.keys do
				if i > 1 then
					put(out, ",")
				end
				put(out, json_text(shape.names[i]) .. ":")
				encode(x[k], kinds[i], out)
			end
			put(out, "}")
		elseif kind.array then
			local keys, items = {}, {}
			local in_order = true
			local count = 0
			for k, v in V.each(x) do
				count += 1
				keys[count] = k
				items[count] = v
				if k ~= count - 1 then
					in_order = false
				end
			end
			if in_order then
				put(out, "[")
				for i = 1, count do
					if i > 1 then
						put(out, ",")
					end
					encode(items[i], kind.array, out)
				end
				put(out, "]")
			else
				put(out, "{")
				for i = 1, count do
					if i > 1 then
						put(out, ",")
					end
					put(out, json_text(key_name(keys[i])) .. ":")
					encode(items[i], kind.array, out)
				end
				put(out, "}")
			end
		elseif kind.grid then
			put(out, "[")
			for y = 0, x.h - 1 do
				if y > 0 then
					put(out, ",")
				end
				put(out, "[")
				for xx = 0, x.w - 1 do
					if xx > 0 then
						put(out, ",")
					end
					encode(x.cells[y * x.w + xx + 1], kind.grid, out)
				end
				put(out, "]")
			end
			put(out, "]")
		else
			stop("Cas doesn't know how to write this value as JSON, which is a bug in Cas.")
		end
	end

	local function is_private(f): boolean
		return string.find(f.marks, "p", 1, true) ~= nil
	end

	-- A module: its public fields but its static ones, "state" for its own state first, and
	-- its parts inside, each where its field is written. What holds other modules is written
	-- as a save keeps it: null for a module, [] for an array of them, a grid of them with
	-- every square null. What's happening (timers, tasks, tweens) and what starts as written
	-- (cooldowns, springs, methods kept as values) are left out.
	function encode_module(x, out)
		local module = getmetatable(x)
		local fields, state = fields_of(module)
		put(out, "{")
		local count = 0
		local option = rawget(x, "v_state")
		if state ~= nil and option ~= nil then
			put(out, '"state":' .. json_text(option.path))
			count = 1
		end
		for _, f in fields do
			if is_private(f) then
				continue
			end
			local how = kept_as(f)
			if how == "activity" or how == "start" then
				continue
			end
			if count > 0 then
				put(out, ",")
			end
			count += 1
			put(out, json_text(f.name) .. ":")
			local value = rawget(x, f.key)
			if how == "value" then
				encode(value, f.kind, out)
			elseif how == "part" then
				if V.gone(value) then
					put(out, "null")
				else
					encode_module(value, out)
				end
			else
				-- Holds modules.
				local kind = f.kind
				if type(kind) == "table" and kind.array and not V.gone(value) then
					put(out, "[]")
				elseif type(kind) == "table" and kind.grid and not V.gone(value) then
					local row = if value.w > 0 then "[null" .. string.rep(",null", value.w - 1) .. "]" else "[]"
					local rows = table.create(value.h, row)
					put(out, "[" .. table.concat(rows, ",") .. "]")
				else
					put(out, "null")
				end
			end
		end
		put(out, "}")
	end

	function V.json_write(value, kind): string
		local out = {}
		encode(value, kind, out)
		return table.concat(out)
	end

	-------------------------------------------------------------------------------------------
	-- Reading. Each fitting gives true and the value, or false and why, in words that follow
	-- the place's name: "should be a whole number (int), but the text has \"ten\"".

	-- What the text has, as a message shows it.
	local function shown_json(j): string
		if type(j) == "string" then
			local cut = j
			if utf8.len(j) and utf8.len(j) > 24 then
				cut = string.sub(j, 1, utf8.offset(j, 25) - 1) .. "…"
			elseif #j > 24 and not utf8.len(j) then
				cut = string.sub(j, 1, 24) .. "…"
			end
			-- As JSON writes it, so a new line shows as `\n`, not as a line of its own.
			return json_text(cut)
		elseif type(j) == "number" then
			if j == math.floor(j) and math.abs(j) < 1e15 then
				return string.format("%d", j)
			end
			return tostring(j)
		elseif type(j) == "boolean" then
			return tostring(j)
		elseif getmetatable(j) == LIST then
			return if #j == 0 then "an empty list, `[]`" else "a list, `[…]`"
		elseif getmetatable(j) == OBJECT then
			return if #j.names == 0 then "an object, `{}`" else "an object, `{…}`"
		end
		return "null"
	end

	local function an(word: string): string
		if string.match(word, "^`?[AEIOUaeiou]") then
			return "an " .. word
		end
		return "a " .. word
	end

	local function state_name(state): string
		local first = state[1]
		local name = if first then first.state else "state"
		return (V.host_names and V.host_names[name]) or name
	end

	-- What a kind wants, in words.
	local function wanted(kind): string
		if type(kind) == "string" then
			if kind == "int" then
				return "a whole number (int)"
			elseif kind == "float" then
				return "a number (float)"
			elseif kind == "bigInt" then
				return "a whole number (bigInt), as text in quotes or a number"
			elseif kind == "bool" then
				return "true or false (bool)"
			elseif kind == "string" then
				return "text in quotes (string)"
			elseif kind == "key" then
				return "a whole number or text in quotes (key)"
			elseif kind == "Vector2" then
				return 'an object with "x" and "y" (Vector2)'
			elseif kind == "Vector3" then
				return 'an object with "x", "y" and "z" (Vector3)'
			elseif kind == "Rotation" then
				return 'an object with "x", "y" and "z", in degrees (Rotation)'
			elseif kind == "Colour" then
				return 'an object with "r", "g" and "b", and "a" if you like, each from 0 to 1 (Colour)'
			elseif kind == "Random" then
				return "a whole number from 1 to 2147483646 (Random)"
			end
			return "a value"
		elseif kind.state then
			local examples = {}
			for i = 1, math.min(3, #kind.state) do
				table.insert(examples, '"' .. kind.state[i].path .. '"')
			end
			return "one of `" .. state_name(kind.state) .. "`'s options, as text, like " .. table.concat(examples, " or ")
		elseif kind.named then
			if kind.module then
				return "the name of a module that is or is built on `" .. shown_of(kind.module) .. "`, as text, like \"" .. shown_of(kind.module) .. '"'
			elseif kind.can then
				return "the name of a module that can `" .. tostring(kind.can) .. "`, as text"
			end
			return "the name of a module, as text"
		elseif kind.module then
			return "an object of " .. an("`" .. shown_of(kind.module) .. "`") .. "'s fields"
		elseif kind.data then
			return "an object of " .. an("`" .. (kind.data.shown or kind.data.word) .. "`") .. "'s values"
		elseif kind.array then
			return "a list, or an object (Array(" .. tostring(kind.tag) .. "))"
		elseif kind.grid then
			return "a list of rows, each a list of the same length (Grid(" .. tostring(kind.tag) .. "))"
		end
		return "a value"
	end

	-- `where` names the place: "" for the whole text, `hp`, `items[2].price`.
	local function place(where: string): string
		if where == "" then
			return "the text"
		end
		return "`" .. where .. "`"
	end

	-- "the text has", or "`hp` has": what the text has there.
	local function has(where: string): string
		if where == "" then
			return "the text has"
		end
		return "`" .. where .. "` has"
	end

	local function wrong(where: string, kind, j): (boolean, string)
		return false, place(where) .. " should be " .. wanted(kind) .. ", but " .. (if where == "" then "it has " else "the text has ") .. shown_json(j)
	end

	local function within(where: string, name: string): string
		if where == "" then
			return name
		end
		return where .. "." .. name
	end

	local function shown_key(k): string
		if type(k) == "number" then
			return V.int_text(k)
		elseif type(k) == "string" then
			return json_text(k)
		end
		return option_name(k)
	end

	-- A number fitting, or why not: `part` names it.
	local function number_part(j, where: string, kind)
		if type(j) ~= "number" then
			return wrong(where, kind, j)
		end
		if j ~= j or j == math.huge or j == -math.huge then
			return false, has(where) .. " a number too big for Cas to hold"
		end
		return true, j
	end

	-- An object's numbers by name, for vectors, rotations and colours: each must be there
	-- unless it has a fallback.
	local function parts_of(j, where: string, kind, names, fallbacks)
		if getmetatable(j) ~= OBJECT then
			return wrong(where, kind, j)
		end
		local got = {}
		for i, name in names do
			local part = j.map[name]
			if part == nil or part == JNULL then
				if fallbacks and fallbacks[name] ~= nil then
					got[i] = fallbacks[name]
					continue
				end
				return false, place(where) .. " should be " .. wanted(kind) .. ', but it has no "' .. name .. '"'
			end
			local ok, n = number_part(part, within(where, name), "float")
			if not ok then
				return false, n
			end
			got[i] = n
		end
		return true, got
	end

	-- Reading an array's key from an object's name: a whole number written plainly ("12",
	-- "-3") is that number, an option's state and path ("Mood.Calm") that option, and
	-- anything else text.
	local function key_from_name(name: string)
		if string.match(name, "^%-?[1-9]%d*$") or name == "0" then
			local n = tonumber(name)
			if n and math.abs(n) <= MOST then
				return n
			end
		end
		local state_part, path = string.match(name, "^([%a_][%w_]*)%.(.+)$")
		if state_part then
			local state = V.states[state_part]
			local option = state and state[path]
			if type(option) == "table" and not option.group then
				return option
			end
		end
		return name
	end

	local fit
	local module_plan

	function fit(j, kind, where: string)
		if j == JNULL then
			return true, nil
		end
		if type(kind) == "string" then
			if kind == "int" then
				if type(j) ~= "number" or j ~= math.floor(j) then
					return wrong(where, kind, j)
				end
				if not whole(j) then
					return false, has(where) .. " " .. shown_json(j) .. ", too big for a whole number (int), which holds up to 9007199254740991. A `bigInt` holds bigger ones"
				end
				return true, j
			elseif kind == "float" then
				return number_part(j, where, kind)
			elseif kind == "bigInt" then
				local digits, minus
				if type(j) == "string" then
					minus, digits = string.match(j, "^(%-?)(%d+)$")
				elseif type(j) == "number" and whole(j) then
					minus, digits = if j < 0 then "-" else "", string.format("%d", math.abs(j))
				end
				if digits == nil then
					return wrong(where, kind, j)
				end
				local big = V.big_written(digits)
				if minus == "-" then
					big = V.big_negative(big)
				end
				return true, big
			elseif kind == "bool" then
				if type(j) ~= "boolean" then
					return wrong(where, kind, j)
				end
				return true, j
			elseif kind == "string" then
				if type(j) ~= "string" then
					return wrong(where, kind, j)
				end
				return true, j
			elseif kind == "key" then
				if type(j) == "string" then
					return true, key_from_name(j)
				elseif whole(j) then
					return true, j
				end
				return wrong(where, kind, j)
			elseif kind == "Vector2" then
				local ok, p = parts_of(j, where, kind, { "x", "y" })
				if not ok then
					return false, p
				end
				return true, V.v2(p[1], p[2])
			elseif kind == "Vector3" or kind == "Rotation" then
				local ok, p = parts_of(j, where, kind, { "x", "y", "z" })
				if not ok then
					return false, p
				end
				if kind == "Rotation" then
					return true, V.rot(p[1], p[2], p[3])
				end
				return true, V.v3(p[1], p[2], p[3])
			elseif kind == "Colour" then
				local ok, p = parts_of(j, where, kind, { "r", "g", "b", "a" }, { a = 1 })
				if not ok then
					return false, p
				end
				for i, name in { "r", "g", "b", "a" } do
					if p[i] < 0 or p[i] > 1 then
						local hint = if p[i] > 1 and p[i] <= 255 then " (a number from 0 to 255 is that number divided by 255)" else ""
						return false, place(within(where, name)) .. " should be from 0 to 1, but the text has " .. shown_json(p[i]) .. hint
					end
				end
				return true, V.colour(p[1], p[2], p[3], p[4])
			elseif kind == "Random" then
				if not whole(j) or j < 1 or j > 2147483646 then
					return wrong(where, kind, j)
				end
				return true, random.own_at(j)
			end
			return false, place(where) .. " can't be read from JSON"
		elseif kind.state then
			local option = if type(j) == "string" then kind.state[j] else nil
			if type(option) ~= "table" or option.group then
				local _, why = wrong(where, kind, j)
				return false, why
			end
			return true, option
		elseif kind.named then
			local module = if type(j) == "string" then V.template_named(j) else nil
			if module == nil or rawget(module, "__module") ~= true or rawget(module, "__one") then
				return wrong(where, kind, j)
			end
			local one = setmetatable({}, module)
			if (kind.module and not V.like(one, kind.module)) or (kind.can and not V.can(one, kind.can)) then
				return wrong(where, kind, j)
			end
			return true, module
		elseif kind.module ~= nil then
			if getmetatable(j) ~= OBJECT then
				return wrong(where, kind, j)
			end
			local ok, plan = module_plan(j, kind.module, where, true)
			if not ok then
				return false, plan
			end
			return true, made_from(kind.module, plan)
		elseif kind.data then
			if getmetatable(j) ~= OBJECT then
				return wrong(where, kind, j)
			end
			local shape = kind.data
			local kinds = shape_kinds(shape)
			local made = {}
			for i, k in shape.keys do
				local name = shape.names[i]
				local part = j.map[name]
				if part ~= nil then
					local ok, v = fit(part, kinds[i], within(where, name))
					if not ok then
						return false, v
					end
					made[k] = v
				end
			end
			return true, setmetatable(made, shape)
		elseif kind.array then
			local item_kind = kind.array
			local pairs
			if getmetatable(j) == LIST then
				pairs = table.create(#j * 2)
				for i, item in j do
					local ok, v = fit(item, item_kind, where .. "[" .. (i - 1) .. "]")
					if not ok then
						return false, v
					end
					pairs[#pairs + 1] = i - 1
					pairs[#pairs + 1] = V.keep(v)
				end
			elseif getmetatable(j) == OBJECT then
				pairs = table.create(#j.names * 2)
				local used = {}
				for _, name in j.names do
					local k = key_from_name(name)
					if used[k] then
						return false, place(where) .. " has the key " .. shown_key(k) .. " twice in the text"
					end
					used[k] = true
					local ok, v = fit(j.map[name], item_kind, where .. "[" .. shown_key(k) .. "]")
					if not ok then
						return false, v
					end
					pairs[#pairs + 1] = k
					pairs[#pairs + 1] = V.keep(v)
				end
			else
				return wrong(where, kind, j)
			end
			return true, V.map(pairs, kind.tag)
		elseif kind.grid then
			if getmetatable(j) ~= LIST then
				return wrong(where, kind, j)
			end
			local h = #j
			local w = 0
			for y, row in j do
				if getmetatable(row) ~= LIST then
					return false, place(where) .. " should be " .. wanted(kind) .. ", but its row " .. (y - 1) .. " is " .. shown_json(row)
				end
				if y == 1 then
					w = #row
				elseif #row ~= w then
					return false, place(where) .. " should be " .. wanted(kind) .. ", but its row " .. (y - 1) .. " has " .. #row .. (if #row == 1 then " square" else " squares") .. " and row 0 has " .. w
				end
			end
			local g = V.grid(w, h, nil, kind.tag)
			for y, row in j do
				for x, square in row do
					local ok, v = fit(square, kind.grid, where .. "[" .. (x - 1) .. ", " .. (y - 1) .. "]")
					if not ok then
						return false, v
					end
					g.cells[(y - 1) * w + x] = V.keep(v)
				end
			end
			return true, g
		end
		return false, place(where) .. " can't be read from JSON"
	end

	-- A plan for making a module of `module` from the object `j` (as saves.luau's), or for
	-- putting its values back into one (`fresh` false): the public fields the text names,
	-- the parts it has objects for, and "state". Everything is fitted before anything is
	-- made or changed. A new one also has what holds other modules made empty, as a save's
	-- reading does; put back into one, those are left as they are.
	function module_plan(j, module, where: string, fresh: boolean)
		local fields, state = fields_of(module)
		local plan = { given = {}, activity = {}, parts = {}, state = nil }
		for _, f in fields do
			local how = kept_as(f)
			if how == "activity" then
				if fresh then
					table.insert(plan.activity, f.key)
				end
				continue
			end
			if is_private(f) then
				continue
			end
			local found = j.map[f.name]
			if how == "value" then
				if found ~= nil then
					local ok, v = fit(found, f.kind, within(where, f.name))
					if not ok then
						return false, v
					end
					plan.given[f.key] = { v }
				end
			elseif how == "part" then
				local part = type(f.kind) == "table" and f.kind.module
				if part and getmetatable(found) == OBJECT then
					local ok, sub = module_plan(found, part, within(where, f.name), fresh)
					if not ok then
						return false, sub
					end
					plan.parts[f.key] = sub
				elseif found ~= nil and found ~= JNULL and part then
					return wrong(within(where, f.name), { module = part }, found)
				end
			elseif how == "modules" and fresh then
				local kind = f.kind
				if type(kind) == "table" and kind.array then
					plan.given[f.key] = { V.list({}, kind.tag) }
				elseif type(kind) == "table" and kind.grid then
					local w, h = 0, 0
					if getmetatable(found) == LIST then
						h = #found
						w = if getmetatable(found[1]) == LIST then #found[1] else 0
					end
					plan.given[f.key] = { V.grid(w, h, nil, kind.tag) }
				else
					plan.given[f.key] = { nil }
				end
			end
		end
		local option = j.map.state
		if state ~= nil and option ~= nil and option ~= JNULL then
			local ok, o = fit(option, { state = state }, within(where, "state"))
			if not ok then
				return false, o
			end
			plan.state = o
		end
		return true, plan
	end

	-- Where the text went wrong, counted in letters from 1.
	local function letter_at(text: string, at: number): number
		return (utf8.len(text, 1, math.max(at - 1, 0)) or (at - 1)) + 1
	end

	-- The text read, or false and why it isn't JSON.
	local function read_text(text)
		if text == nil then
			return false, "it was given nothing, not text"
		end
		if string.find(text, "^[ \t\r\n]*$") then
			return false, "the text is empty"
		end
		local j, why, at = parse(text)
		if j == nil then
			return false, "the text isn't JSON: at letter " .. letter_at(text, at or 1) .. ", " .. why
		end
		return true, j
	end

	-- `Json.read(text)`, as `kind`. `fix` is the end of the warning: how to deal with it.
	function V.json_read(text, kind, fix: string)
		local ok, j = read_text(text)
		local value
		if ok then
			ok, value = fit(j, kind, "")
		else
			value = j
		end
		if not ok then
			V.warn("Json.read gave nothing: " .. value .. ". " .. fix)
			return nil
		end
		return value
	end

	-- `Json.read(text, Game);`: the text's values put back into the module `m`, or nothing
	-- changed when anything doesn't fit. `name` is `m` as written.
	function V.json_read_into(text, m, name: string)
		local module = getmetatable(m)
		local ok, j = read_text(text)
		local why
		if ok then
			if getmetatable(j) ~= OBJECT then
				ok, why = wrong("", { module = module }, j)
			else
				ok, why = module_plan(j, module, "", false)
			end
		else
			why = j
		end
		if not ok then
			V.warn("Json.read changed nothing in `" .. name .. "`: " .. why .. ". Check the text: `" .. name .. "` keeps the values it had.")
			return
		end
		put_back(m, why)
	end
end
