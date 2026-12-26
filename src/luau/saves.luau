---------------------------------------------------------------------------------------------
-- Saving and loading: Save.write, Save.read, Save.has and Save.delete.
--
-- A save is kept as JSON text, by its name, in a store the runtime is given when it starts:
-- `cas run` keeps each in a file in the project's saves folder, `cas test` keeps them in
-- memory, and an engine can give its own. The store has read, write, has and delete, each
-- taking a save's name in small letters (so "Slot1" and "slot1" are one save on every
-- computer), and name_problem, giving why a name won't do, or nothing.
--
-- What's written and read is said by a kind the writer gives: a word ("int", "Vector3",
-- "key"), { state = … } for a state's option, { data = shape } for a data block, and
-- { array = kind, tag = … } or { grid = kind, tag = … }. Reading checks every value against
-- its kind, and gives nothing if anything doesn't fit: never half a value.
--
-- The file: {"cas": 1, "value": …}. Ints are numbers, floats numbers with a point, bigInts
-- text, options their path ("ActiveGame.Combat"), vectors and rotations lists of numbers
-- (rotations in degrees), colours [r, g, b, a], a game's own generator the whole number it's
-- got to, data blocks objects by their values' names,
-- arrays lists (or {"keys": […], "items": […]} when their keys aren't just 0, 1, 2…), grids
-- {"width": …, "height": …, "squares": […]}, and nothing is null.

local saves_store = store

-- What Json (json.luau) shares with Save: reading JSON text, writing text in quotes, and
-- working out a module's fields and making one quietly.
local SAVING = {}

do
	-- Why a save's name won't do, or nothing, for a store that doesn't say (0.48): an engine
	-- running this runtime with a store of its own. The same as the checker's good_save_name
	-- and bad_name_message (src/checker/saves.rs) for every name of plain ASCII, with the same
	-- words; letters from 128 up are let through, as only Rust can tell letters from signs.
	local function windows_keeps(name: string): boolean
		local small = string.lower((string.gsub(name, " +$", "")))
		if small == "con" or small == "prn" or small == "aux" or small == "nul" then
			return true
		end
		local rest = string.match(small, "^com(.*)$") or string.match(small, "^lpt(.*)$")
		return rest ~= nil
			and (string.match(rest, "^%d$") ~= nil or rest == "\u{b9}" or rest == "\u{b2}" or rest == "\u{b3}")
	end

	local function letters(s: string, most: number): string
		local cut = utf8.offset(s, most + 1)
		return if cut then string.sub(s, 1, cut - 1) else s
	end

	-- Whether a name is only spaces: those Unicode counts as spaces too, as Rust's `trim` does.
	local function all_spaces(name: string): boolean
		for _, c in utf8.codes(name) do
			local space = (c >= 9 and c <= 13) or c == 32 or c == 0x85 or c == 0xa0 or c == 0x1680
				or (c >= 0x2000 and c <= 0x200a) or c == 0x2028 or c == 0x2029 or c == 0x202f
				or c == 0x205f or c == 0x3000
			if not space then
				return false
			end
		end
		return true
	end

	local function name_problem(name: string): string?
		local count = utf8.len(name)
		if count == nil then
			name, count = "\u{fffd}", 1
		end
		if all_spaces(name) then
			return 'A save needs a name, so it can be found again: give it one, like "slot1".'
		end
		local fine = not string.find(name, "[%z\1-\31\33-\44\46\47\58-\64\91-\94\96\123-\127]")
		if fine and windows_keeps(name) then
			-- `com1` becomes `com_1`, `con` becomes `con1`.
			local kept = string.gsub(name, " +$", "")
			local other = if #kept > 3 then string.sub(kept, 1, 3) .. "_" .. string.sub(kept, 4) else kept .. "1"
			return '"' .. name .. '" is a name Windows keeps for itself, so a save can\'t use it: no file on Windows can have it. Give it another, like "'
				.. other
				.. '".'
		end
		if count > 64 then
			return 'A save\'s name is at most 64 letters long, and "'
				.. letters(name, 20)
				.. '…" is longer. Use a shorter one, like "slot1".'
		end
		if fine then
			return nil
		end
		local fixed = letters((string.gsub(name, "[%z\1-\31\33-\44\46\47\58-\64\91-\94\96\123-\127]", "_")), 64)
		return "A save's name is made of letters, digits, spaces, `_` and `-`, so it works as a file's name on every computer, and \""
			.. name
			.. '" has something else in it. Try "'
			.. fixed
			.. '".'
	end

	local function check_name(name: string): string
		local store = saves_store
		local wrong = if store ~= nil and store.name_problem then store.name_problem(name) else name_problem(name)
		if wrong then
			stop(wrong)
		end
		return V.lower(name)
	end

	local function the_store()
		if saves_store == nil then
			stop("Saving isn't set up where this program runs, so nothing can be saved or loaded here.")
		end
		return saves_store
	end

	-------------------------------------------------------------------------------------------
	-- Writing JSON

	local function json_text(s: string): string
		local out = string.gsub(s, '[%c"\\]', function(c)
			if c == '"' then
				return '\\"'
			elseif c == "\\" then
				return "\\\\"
			elseif c == "\n" then
				return "\\n"
			elseif c == "\t" then
				return "\\t"
			elseif c == "\r" then
				return "\\r"
			end
			return string.format("\\u%04x", string.byte(c))
		end)
		return '"' .. out .. '"'
	end

	local function number_text(x: number, float: boolean): string
		if x ~= x or x == math.huge or x == -math.huge then
			stop("A number too big to write down (" .. tostring(x) .. ") can't be saved. Keep numbers within reach, like with `Maths.clamp`.")
		end
		if not float then
			return V.int_text(x)
		end
		if x == 0 then
			return "0.0"
		end
		local s = string.format("%.17g", x)
		if not string.find(s, "[%.e]") then
			s ..= ".0"
		end
		return s
	end

	local function shape_kinds(shape)
		local kinds = rawget(shape, "kind_list")
		if kinds == nil then
			kinds = shape.kinds()
			rawset(shape, "kind_list", kinds)
		end
		return kinds
	end

	local encode
	local encode_module

	local function key_text(k): string
		if type(k) == "number" then
			return number_text(k, false)
		elseif type(k) == "string" then
			return json_text(k)
		elseif V.is_module(k) then
			stop(
				"A module used as a key (" .. V.show_any(k) .. ") can't be saved: a save holds values, and a module as a key is the living thing itself. Key it by something that can be saved instead, like the module's name: `loot[goblin.name]`."
			)
		end
		-- An option: its state's name and its path.
		return '{"state": ' .. json_text(k.state) .. ', "option": ' .. json_text(k.path) .. "}"
	end

	function encode(x, kind, out)
		if x == nil or x == V.NONE or V.gone(x) then
			table.insert(out, "null")
			return
		end
		if type(kind) == "string" then
			if kind == "int" then
				table.insert(out, number_text(x, false))
			elseif kind == "float" then
				table.insert(out, number_text(x, true))
			elseif kind == "bigInt" then
				table.insert(out, json_text(V.big_text(x)))
			elseif kind == "bool" then
				table.insert(out, tostring(x))
			elseif kind == "string" then
				table.insert(out, json_text(x))
			elseif kind == "key" then
				table.insert(out, key_text(x))
			elseif kind == "Vector2" then
				table.insert(out, "[" .. number_text(x.x, true) .. ", " .. number_text(x.y, true) .. "]")
			elseif kind == "Vector3" or kind == "Rotation" then
				table.insert(
					out,
					"["
						.. number_text(x.x, true)
						.. ", "
						.. number_text(x.y, true)
						.. ", "
						.. number_text(x.z, true)
						.. "]"
				)
			elseif kind == "Random" then
				-- A game's own generator: where it's got to in its numbers.
				table.insert(out, number_text(x.state, false))
			elseif kind == "Colour" then
				table.insert(
					out,
					"["
						.. number_text(x.r, true)
						.. ", "
						.. number_text(x.g, true)
						.. ", "
						.. number_text(x.b, true)
						.. ", "
						.. number_text(x.a, true)
						.. "]"
				)
			else
				stop("This value can't be saved: only numbers, text, true and false, vectors, rotations, colours, options, data blocks, and arrays and grids of them can.")
			end
		elseif kind.state then
			table.insert(out, json_text(x.path))
		elseif kind.named then
			-- A `Blueprint`: the module's name.
			table.insert(out, json_text(rawget(x, "__shown") or x.__name))
		elseif kind.module ~= nil or kind.can then
			encode_module(x, out)
		elseif kind.data then
			local shape = getmetatable(x)
			local kinds = shape_kinds(shape)
			table.insert(out, "{")
			for i, k in shape.keys do
				if i > 1 then
					table.insert(out, ", ")
				end
				table.insert(out, json_text(shape.names[i]) .. ": ")
				encode(x[k], kinds[i], out)
			end
			table.insert(out, "}")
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
			if not in_order then
				table.insert(out, '{"keys": [')
				for i, k in keys do
					if i > 1 then
						table.insert(out, ", ")
					end
					table.insert(out, key_text(k))
				end
				table.insert(out, '], "items": ')
			end
			table.insert(out, "[")
			for i = 1, count do
				if i > 1 then
					table.insert(out, ", ")
				end
				encode(items[i], kind.array, out)
			end
			table.insert(out, "]")
			if not in_order then
				table.insert(out, "}")
			end
		elseif kind.grid then
			table.insert(out, '{"width": ' .. x.w .. ', "height": ' .. x.h .. ', "squares": [')
			for i = 1, x.w * x.h do
				if i > 1 then
					table.insert(out, ", ")
				end
				encode(x.cells[i], kind.grid, out)
			end
			table.insert(out, "]}")
		else
			stop("Cas doesn't know how to save this value, which is a bug in Cas.")
		end
	end

	-------------------------------------------------------------------------------------------
	-- Reading JSON. Anything that isn't JSON gives nothing back, never a stop: a save file
	-- can be changed or broken outside the game.

	local JNULL = {}
	local LIST = {}
	local OBJECT = {}

	-- JSON nested deeper than this isn't read: no Cas value is nested so deep.
	local DEEPEST = 500

	local ESCAPED = { ['"'] = '"', ["\\"] = "\\", ["/"] = "/", b = "\b", f = "\f", n = "\n", r = "\r", t = "\t" }

	-- Reads JSON text. Gives the value (JNULL for null, LIST and OBJECT tables for lists and
	-- objects, an object keeping its names in the order written in `names`), or nil, why
	-- in plain words, and the letter it went wrong at.
	local function parse(text: string)
		local at = 1
		local depth = 0
		local why, where = nil, nil
		local function fail(message: string, place: number?)
			if why == nil then
				why, where = message, place or at
			end
			return nil
		end
		local function space()
			at = string.find(text, "[^ \t\r\n]", at) or (#text + 1)
		end
		local function found(): string
			local c = string.sub(text, at, at)
			if c == "" then
				return "the text ends"
			end
			local piece = string.match(text, "^[%w_%.%-+]+", at) or c
			if #piece > 12 then
				piece = string.sub(piece, 1, 12) .. "…"
			end
			return "the text has `" .. piece .. "`"
		end
		local value
		local function str(): string?
			-- `at` is on the opening quote.
			local start = at
			local parts = {}
			local i = at + 1
			while true do
				local plain_to = string.find(text, '[%z\1-\31"\\]', i)
				if plain_to == nil then
					return fail("a text in quotes isn't closed with a `\"`", start)
				end
				if plain_to > i then
					table.insert(parts, string.sub(text, i, plain_to - 1))
				end
				i = plain_to
				local c = string.sub(text, i, i)
				if c == '"' then
					at = i + 1
					return table.concat(parts)
				elseif c == "\\" then
					local e = string.sub(text, i + 1, i + 1)
					local plain = ESCAPED[e]
					if plain then
						table.insert(parts, plain)
						i += 2
					elseif e == "u" then
						local hex = string.sub(text, i + 2, i + 5)
						local code = if string.match(hex, "^%x%x%x%x$") then tonumber(hex, 16) else nil
						if code == nil then
							return fail("`\\u` is followed by four hex digits, like `\\u00e9`", i)
						end
						i += 6
						if code >= 0xD800 and code <= 0xDBFF then
							-- The first half of a pair, as JSON writes letters beyond \uffff.
							local low = if string.sub(text, i, i + 1) == "\\u" then tonumber(string.match(string.sub(text, i + 2, i + 5), "^%x%x%x%x$") or "", 16) else nil
							if low == nil or low < 0xDC00 or low > 0xDFFF then
								return fail("`\\u" .. hex .. "` is half of a letter, and its other half isn't after it", i - 6)
							end
							code = 0x10000 + (code - 0xD800) * 0x400 + (low - 0xDC00)
							i += 6
						elseif code >= 0xDC00 and code <= 0xDFFF then
							return fail("`\\u" .. hex .. "` is half of a letter, and its first half isn't before it", i - 6)
						end
						table.insert(parts, utf8.char(code))
					else
						return fail("a `\\` in text in quotes is followed by one of `\"\\/bfnrtu`", i)
					end
				else
					return fail("a text in quotes has a new line or another control letter in it: write it `\\n`", i)
				end
			end
		end
		function value()
			space()
			local c = string.sub(text, at, at)
			if c == "{" or c == "[" then
				depth += 1
				if depth > DEEPEST then
					return fail("it's nested more than " .. DEEPEST .. " deep")
				end
			end
			if c == "{" then
				at += 1
				local map, names = {}, {}
				space()
				if string.sub(text, at, at) == "}" then
					at += 1
					depth -= 1
					return setmetatable({ map = map, names = names }, OBJECT)
				end
				while true do
					space()
					if string.sub(text, at, at) ~= '"' then
						return fail("an object's names are written in double quotes, like `\"hp\": 10`, but " .. found())
					end
					local name_at = at
					local k = str()
					if k == nil then
						return nil
					end
					if map[k] ~= nil then
						return fail("the name " .. json_text(k) .. " is in one object twice", name_at)
					end
					space()
					if string.sub(text, at, at) ~= ":" then
						return fail("a `:` should come after " .. json_text(k) .. ", but " .. found())
					end
					at += 1
					local v = value()
					if v == nil then
						return nil
					end
					map[k] = v
					table.insert(names, k)
					space()
					local next = string.sub(text, at, at)
					if next == "}" then
						at += 1
						depth -= 1
						return setmetatable({ map = map, names = names }, OBJECT)
					elseif next ~= "," then
						return fail("a `,` or `}` should come next, but " .. found())
					end
					at += 1
				end
			elseif c == "[" then
				at += 1
				local list = {}
				space()
				if string.sub(text, at, at) == "]" then
					at += 1
					depth -= 1
					return setmetatable(list, LIST)
				end
				while true do
					local v = value()
					if v == nil then
						return nil
					end
					table.insert(list, v)
					space()
					local next = string.sub(text, at, at)
					if next == "]" then
						at += 1
						depth -= 1
						return setmetatable(list, LIST)
					elseif next ~= "," then
						return fail("a `,` or `]` should come next, but " .. found())
					end
					at += 1
				end
			elseif c == '"' then
				return str()
			elseif string.sub(text, at, at + 3) == "true" then
				at += 4
				return true
			elseif string.sub(text, at, at + 4) == "false" then
				at += 5
				return false
			elseif string.sub(text, at, at + 3) == "null" then
				at += 4
				return JNULL
			end
			-- A number, written as JSON writes them: -12, 0.5, 3e8.
			local number = string.match(text, "^-?%d+", at)
			if number ~= nil then
				if string.match(number, "^-?0%d") then
					return fail("a number doesn't start with 0 unless it's 0 or 0.something, but " .. found())
				end
				local point = string.match(text, "^%.%d+", at + #number)
				if point then
					number ..= point
				elseif string.sub(text, at + #number, at + #number) == "." then
					return fail("a number's `.` has digits after it, like `2.0`, but " .. found())
				end
				local power = string.match(text, "^[eE][-+]?%d+", at + #number)
				if power then
					number ..= power
				end
				at += #number
				return tonumber(number)
			end
			if c == "" then
				return fail("a value should come next, but the text ends")
			end
			return fail("a value (a number, text in quotes, true, false, null, a list or an object) should come next, but " .. found())
		end
		local v = value()
		if v == nil then
			return nil, why, where
		end
		space()
		if at <= #text then
			return nil, "the value ends before the text does: after it, " .. found(), at
		end
		return v
	end

	-------------------------------------------------------------------------------------------
	-- Fitting what was read to the kind it's read as. Each gives false when it doesn't fit.

	local MOST = 9007199254740991

	local function whole(j): boolean
		return type(j) == "number" and j == math.floor(j) and math.abs(j) <= MOST
	end

	local function numbers(j, count: number): boolean
		if getmetatable(j) ~= LIST or #j ~= count then
			return false
		end
		for _, n in j do
			if type(n) ~= "number" then
				return false
			end
		end
		return true
	end

	local function read_key(j)
		if whole(j) or type(j) == "string" then
			return true, j
		end
		if getmetatable(j) == OBJECT then
			local state = V.states[j.map.state]
			local path = j.map.option
			if state and type(path) == "string" and type(state[path]) == "table" and not state[path].group then
				return true, state[path]
			end
		end
		return false
	end

	local fit

	function fit(j, kind)
		if j == JNULL then
			return true, nil
		end
		if type(kind) == "string" then
			if kind == "int" then
				return whole(j), j
			elseif kind == "float" then
				return type(j) == "number", j
			elseif kind == "bigInt" then
				if type(j) ~= "string" then
					return false
				end
				local minus, digits = string.match(j, "^(%-?)(%d+)$")
				if digits == nil then
					return false
				end
				local big = V.big_written(digits)
				if minus == "-" then
					big = V.big_negative(big)
				end
				return true, big
			elseif kind == "bool" then
				return type(j) == "boolean", j
			elseif kind == "string" then
				return type(j) == "string", j
			elseif kind == "key" then
				return read_key(j)
			elseif kind == "Vector2" then
				if not numbers(j, 2) then
					return false
				end
				return true, V.v2(j[1], j[2])
			elseif kind == "Vector3" or kind == "Rotation" then
				if not numbers(j, 3) then
					return false
				end
				if kind == "Rotation" then
					return true, V.rot(j[1], j[2], j[3])
				end
				return true, V.v3(j[1], j[2], j[3])
			elseif kind == "Random" then
				if not whole(j) or j < 1 or j > 2147483646 then
					return false
				end
				return true, random.own_at(j)
			elseif kind == "Colour" then
				if not numbers(j, 4) then
					return false
				end
				for _, n in j do
					if n < 0 or n > 1 then
						return false
					end
				end
				return true, V.colour(j[1], j[2], j[3], j[4])
			end
			return false
		elseif kind.state then
			if type(j) ~= "string" then
				return false
			end
			local option = kind.state[j]
			return type(option) == "table" and not option.group, option
		elseif kind.named then
			-- A `Blueprint`, by the module's name: one still in the program, made with `new`, and
			-- built on (or able to) what the kind names.
			local module = if type(j) == "string" then V.template_named(j) else nil
			if module == nil or rawget(module, "__module") ~= true or rawget(module, "__one") then
				return false
			end
			local one = setmetatable({}, module)
			if (kind.module and not V.like(one, kind.module)) or (kind.can and not V.can(one, kind.can)) then
				return false
			end
			return true, module
		elseif kind.data then
			if getmetatable(j) ~= OBJECT then
				return false
			end
			local shape = kind.data
			local kinds = shape_kinds(shape)
			local made = {}
			local seen = 0
			for i, k in shape.keys do
				local part = j.map[shape.names[i]]
				if part == nil then
					return false
				end
				seen += 1
				local ok, v = fit(part, kinds[i])
				if not ok then
					return false
				end
				made[k] = v
			end
			for _ in j.map do
				seen -= 1
			end
			if seen ~= 0 then
				return false -- values this data block doesn't have
			end
			return true, setmetatable(made, shape)
		elseif kind.array then
			local keys, items = nil, j
			if getmetatable(j) == OBJECT then
				local count = 0
				for _ in j.map do
					count += 1
				end
				keys, items = j.map.keys, j.map.items
				if count ~= 2 or getmetatable(keys) ~= LIST or getmetatable(items) ~= LIST or #keys ~= #items then
					return false
				end
			elseif getmetatable(j) ~= LIST then
				return false
			end
			local pairs = table.create(#items * 2)
			local used = {}
			for i, item in items do
				local k = i - 1
				if keys then
					local ok, key = read_key(keys[i])
					if not ok or used[key] then
						return false
					end
					used[key] = true
					k = key
				end
				local ok, v = fit(item, kind.array)
				if not ok then
					return false
				end
				pairs[#pairs + 1] = k
				pairs[#pairs + 1] = V.keep(v)
			end
			return true, V.map(pairs, kind.tag)
		elseif kind.grid then
			if getmetatable(j) ~= OBJECT then
				return false
			end
			local w, h, squares = j.map.width, j.map.height, j.map.squares
			if not (whole(w) and whole(h) and w >= 0 and h >= 0) or getmetatable(squares) ~= LIST or #squares ~= w * h then
				return false
			end
			local g = V.grid(w, h, nil, kind.tag)
			for i, square in squares do
				local ok, v = fit(square, kind.grid)
				if not ok then
					return false
				end
				g.cells[i] = V.keep(v)
			end
			return true, g
		end
		return false
	end


	-------------------------------------------------------------------------------------------
	-- Modules (decision 172). A module is saved as {"module": its name, "state": its option,
	-- "fields": {…}, "parts": {…}}: every field but its static ones (which belong to the
	-- template), private and locked ones too, as a host's snapshot has them (host.luau's
	-- `V.module_about`), and each part the same way, inside it. What holds other modules (a
	-- module that isn't a part, an array or grid of them, a plain Array, which could hold
	-- them) isn't saved: it comes back as nothing, an empty array, or a grid of the same size
	-- with nothing in its squares. Timers and tasks are what's happening, so they come back
	-- as nothing; cooldowns and methods kept as values come back as they start.

	local function shown_of(module): string
		return rawget(module, "__shown") or module.__name
	end

	local function an(word: string): string
		if string.match(word, "^[AEIOUaeiou]") then
			return "an `" .. word .. "`"
		end
		return "a `" .. word .. "`"
	end

	local function holds_modules(kind): boolean
		if type(kind) == "string" then
			return kind == "any"
		elseif kind.named then
			return false
		elseif kind.module ~= nil or kind.can then
			return true
		elseif kind.array then
			return holds_modules(kind.array)
		elseif kind.grid then
			return holds_modules(kind.grid)
		end
		return false
	end

	-- How a field is kept: "value" (saved), "part", "modules" (holds modules: not saved),
	-- "activity" (comes back as nothing) or "start" (comes back as it starts).
	local function kept_as(field): string
		local kind = field.kind
		if string.find(field.marks, "a", 1, true) then
			return "part"
		elseif kind == "Task" or kind == "Timer" or kind == "Tween" then
			return "activity"
		elseif kind == "Cooldown" or kind == "Spring" or kind == "method" then
			return "start"
		elseif holds_modules(kind) then
			return "modules"
		end
		return "value"
	end

	-- A module's fields but its static ones, and the state its own `state` is of.
	local function fields_of(module)
		local all, state = V.module_about(module)
		local fields = {}
		for _, f in all do
			if not string.find(f.marks, "s", 1, true) then
				table.insert(fields, f)
			end
		end
		return fields, state
	end

	function encode_module(x, out)
		local module = getmetatable(x)
		local fields, state = fields_of(module)
		table.insert(out, '{"module": ' .. json_text(shown_of(module)))
		local option = rawget(x, "v_state")
		if state ~= nil and option ~= nil then
			table.insert(out, ', "state": ' .. json_text(option.path))
		end
		table.insert(out, ', "fields": {')
		local parts = {}
		local count = 0
		for _, f in fields do
			local how = kept_as(f)
			local value = rawget(x, f.key)
			local grid = how == "modules" and type(f.kind) == "table" and f.kind.grid and not V.gone(value)
			if how == "value" or grid then
				if count > 0 then
					table.insert(out, ", ")
				end
				count += 1
				table.insert(out, json_text(f.name) .. ": ")
				if grid then
					-- Only its size: its squares hold modules.
					table.insert(out, '{"width": ' .. value.w .. ', "height": ' .. value.h .. "}")
				else
					encode(value, f.kind, out)
				end
			elseif how == "part" then
				table.insert(parts, f)
			end
		end
		table.insert(out, "}")
		if #parts > 0 then
			table.insert(out, ', "parts": {')
			for i, f in parts do
				if i > 1 then
					table.insert(out, ", ")
				end
				table.insert(out, json_text(f.name) .. ": ")
				local part = rawget(x, f.key)
				if V.gone(part) then
					table.insert(out, "null")
				else
					encode_module(part, out)
				end
			end
			table.insert(out, "}")
		end
		table.insert(out, "}")
	end

	local function object_or_none(j)
		if j == nil then
			return true, nil
		end
		return getmetatable(j) == OBJECT, j
	end

	-- A plan for making (or putting back) a module of `module` from `j`, a save of one:
	-- { given = { [key] = { value } }, activity = { keys }, parts = { [key] = plan }, state }.
	-- Everything is fitted before anything is made, so a save that doesn't fit makes nothing:
	-- `false` then. Fields the save doesn't have start as written; saved fields the module no
	-- longer has are left out.
	local plan_of

	function plan_of(j, module)
		local ok_fields, fields_j = object_or_none(j.map.fields)
		local ok_parts, parts_j = object_or_none(j.map.parts)
		if not ok_fields or not ok_parts then
			return false
		end
		local fields, state = fields_of(module)
		local plan = { given = {}, activity = {}, parts = {}, state = nil }
		for _, f in fields do
			local how = kept_as(f)
			local saved = fields_j and fields_j.map[f.name]
			if how == "value" then
				if saved ~= nil then
					local ok, v = fit(saved, f.kind)
					if not ok then
						return false
					end
					plan.given[f.key] = { v }
				end
			elseif how == "part" then
				local part_j = parts_j and parts_j.map[f.name]
				local part = type(f.kind) == "table" and f.kind.module
				-- A part saved as another module (changed since) is made afresh.
				if getmetatable(part_j) == OBJECT and part and part_j.map.module == shown_of(part) then
					local sub = plan_of(part_j, part)
					if not sub then
						return false
					end
					plan.parts[f.key] = sub
				end
			elseif how == "modules" then
				local kind = f.kind
				if type(kind) == "table" and kind.array then
					plan.given[f.key] = { V.list({}, kind.tag) }
				elseif type(kind) == "table" and kind.grid and getmetatable(saved) == OBJECT and whole(saved.map.width) and whole(saved.map.height) and saved.map.width >= 0 and saved.map.height >= 0 then
					plan.given[f.key] = { V.grid(saved.map.width, saved.map.height, nil, kind.tag) }
				else
					plan.given[f.key] = { nil }
				end
			elseif how == "activity" then
				table.insert(plan.activity, f.key)
			end
		end
		local option = j.map.state
		if state ~= nil and option ~= nil and option ~= JNULL then
			local ok, o = fit(option, { state = state })
			if not ok or o == nil then
				return false
			end
			plan.state = o
		end
		return plan
	end

	-- The module a save of one names, checked to be what it's read as, or a stop saying why.
	-- `fits(module)` says whether it is; `as` is what it's read as, in words.
	local function saved_module(j, save: string, fits, as: string)
		local name = j.map.module
		local module = if type(name) == "string" then V.template_named(name) else nil
		if module == nil or rawget(module, "__module") ~= true then
			stop(
				'The save "'
					.. save
					.. '" holds '
					.. an(tostring(name))
					.. ", which this program doesn't have any more, so it can't be read as "
					.. as
					.. '. Take it away with `Save.delete("'
					.. save
					.. '")`, or save '
					.. as
					.. " under that name first."
			)
		end
		if not fits(module) then
			stop(
				'The save "'
					.. save
					.. '" holds '
					.. an(shown_of(module))
					.. ", so it can't be read as "
					.. as
					.. ". Read it as "
					.. an(shown_of(module))
					.. ", or save "
					.. as
					.. " under another name."
			)
		end
		return module
	end

	-- The parts' plans, made quietly with them (runtime.luau's `V.new_quiet`).
	local function made_from(module, plan)
		for _, key in plan.activity do
			plan.given[key] = { nil }
		end
		for _, sub in plan.parts do
			for _, key in sub.activity do
				sub.given[key] = { nil }
			end
		end
		return V.new_quiet(module, plan)
	end

	-- Puts a plan's values back into module `m`, its parts' into its parts, and its state in
	-- quietly. What's happening (timers, tasks) is left as it is.
	local put_back

	function put_back(m, plan)
		for key, v in plan.given do
			rawset(m, key, v[1])
		end
		for key, sub in plan.parts do
			local part = rawget(m, key)
			if not V.gone(part) then
				put_back(part, sub)
			end
		end
		if plan.state ~= nil then
			V.load_state(m, plan.state)
		end
	end

	-------------------------------------------------------------------------------------------
	-- Save.write, Save.read, Save.has, Save.delete

	function V.save_write(name: string, value, kind)
		local file = check_name(name)
		local out = { '{"cas": 1, "value": ' }
		encode(value, kind, out)
		table.insert(out, "}\n")
		local problem = the_store().write(file, table.concat(out))
		if problem then
			stop('The save "' .. name .. '" couldn\'t be written: ' .. problem)
		end
	end

	-- What a save holds, read, or nil when there's none, or it isn't a Cas save.
	local function saved_value(name: string)
		local file = check_name(name)
		local text = the_store().read(file)
		if text == nil then
			return nil
		end
		-- A broken file (even one nested too deep to read) is no save at all.
		local read, j = pcall(parse, text)
		if not read or getmetatable(j) ~= OBJECT or j.map.cas ~= 1 or j.map.value == nil then
			return nil
		end
		return j.map.value
	end

	-- A save of a module (decision 172) read as a new one: `Hero h: Save.read("hero");`.
	local function read_module(name: string, j, kind)
		if getmetatable(j) ~= OBJECT then
			return nil
		end
		local as = an(if kind.module then shown_of(kind.module) else tostring(V.host_names and V.host_names[kind.can] or kind.can))
		local module = saved_module(j, name, function(module)
			if rawget(module, "__one") then
				return true -- said below
			end
			local one = setmetatable({}, module)
			if kind.module then
				return V.like(one, kind.module)
			end
			return V.can(one, kind.can)
		end, as)
		if rawget(module, "__one") then
			stop('The save "' .. name .. '" holds the single module `' .. shown_of(module) .. "`, and there's only ever one of it, so it can't be read as a new one. Read it back into it: `Save.read(\"" .. name .. '", ' .. shown_of(module) .. ");`.")
		end
		local plan = plan_of(j, module)
		if not plan then
			return nil
		end
		return made_from(module, plan)
	end

	-- `Save.read("game", Game);`: a save of a module put back into `m`, which must be the
	-- same module. A missing save, or one that doesn't fit, changes nothing.
	function V.save_read_into(name: string, m)
		local j = saved_value(name)
		if getmetatable(j) ~= OBJECT then
			return
		end
		local mine = getmetatable(m)
		local module = saved_module(j, name, function(module)
			return module == mine
		end, an(shown_of(mine)))
		local plan = plan_of(j, module)
		if plan then
			put_back(m, plan)
		end
	end

	function V.save_read(name: string, kind)
		local j = saved_value(name)
		if j == nil then
			return nil
		end
		if type(kind) == "table" and kind.named == nil and (kind.module ~= nil or kind.can) then
			return read_module(name, j, kind)
		end
		local ok, value = fit(j, kind)
		if not ok then
			return nil
		end
		return value
	end

	function V.save_has(name: string): boolean
		return the_store().has(check_name(name))
	end

	function V.save_delete(name: string)
		local file = check_name(name)
		local problem = the_store().delete(file)
		if problem then
			stop('The save "' .. name .. '" couldn\'t be deleted: ' .. problem)
		end
	end

	SAVING.parse, SAVING.JNULL, SAVING.LIST, SAVING.OBJECT = parse, JNULL, LIST, OBJECT
	SAVING.json_text, SAVING.shape_kinds, SAVING.whole = json_text, shape_kinds, whole
	SAVING.kept_as, SAVING.fields_of, SAVING.shown_of = kept_as, fields_of, shown_of
	SAVING.made_from, SAVING.put_back = made_from, put_back
end
