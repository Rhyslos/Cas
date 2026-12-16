---------------------------------------------------------------------------------------------
-- The debugger's side (`cas run --debug`).
--
-- Only a program written for the debugger uses this: it has a mark before each statement,
-- `_L(12, _cas)`, made by `V.debug_marks`, and each piece of Cas code starts by counting
-- its call in `_K` and making `_cas` from it (see src/luau/notes.rs). A mark calls the debugger (`hit`, in Rust)
-- only when it has to: at a breakpoint's line, while stepping or a pause is wanted (`on`), and
-- every few thousand statements, so the debugger can hear the editor while code runs on.
-- Normal runs never load this: it's a chunk of its own, run after the runtime, given its
-- helpers and the inside table the runtime gives back with them.
--
-- It also shows values as Cas shows them, for the editor: each value's text, its type, and
-- what's inside it (a module's state and fields, a data block's values, an array's items, a
-- page at a time).

local V, I = ...
local NONE, HOLE, show = I.NONE, I.HOLE, I.show

-- Stepping keeps to the coroutine it started in, so each task gets a coroutine of its own
-- (see `W.start` in work.luau).
V.fresh_tasks = true

do
	local hit = nil -- the debugger, told of a line: gives back true to stop the program
	local on = false -- whether every mark calls the debugger
	local ticks = 0
	local POLL = 4096 -- the debugger hears the editor at least every this many statements
	local calls = { 0 } -- how many calls of pieces of code so far, counted by the program itself
	local breaks = {} -- each file's lines with a breakpoint, as a set
	local top = nil -- the table holding the top of the file's names

	-- The marks for file number `file`: `_L(line, call)` before each statement, and `_K`, the
	-- count of calls each piece of code adds to as it starts (a sum, not a call, so a method
	-- calling itself for ever runs out of room on the same line as it would without marks).
	function V.debug_marks(file: number)
		local lines = breaks[file]
		if lines == nil then
			lines = {}
			breaks[file] = lines
		end
		local function mark(line: number, call)
			ticks += 1
			if on or lines[line] or ticks >= POLL then
				ticks = 0
				if hit ~= nil and hit(file, line, call or 0) then
					V.quit()
				end
			end
		end
		return mark, calls
	end

	function V.debug_top(t)
		top = t
	end

	-- Values handed to the editor, by number, while the program is paused, so it can ask for
	-- what's inside them. Forgotten when the program goes on.
	local refs = {}

	local function plain(x)
		if x == NONE then
			return nil
		end
		return x
	end

	-- What a value holds, for the editor: how many things, or nothing when it holds none.
	local function inside_count(x): number?
		if type(x) ~= "table" or V.gone(x) then
			return nil
		end
		local meta = getmetatable(x)
		if meta == nil then
			return nil
		end
		local cas = rawget(meta, "__cas")
		if cas == "Array" then
			return V.size(x)
		elseif cas == "Grid" then
			return x.w * x.h
		elseif cas == "Data" then
			return #meta.keys
		elseif rawget(meta, "__module") then
			local n = if rawget(x, "v_state") ~= nil then 3 else 0
			local at = meta
			while at ~= nil do
				local own = rawget(at, "__fields")
				if own then
					n += #own
				end
				at = rawget(at, "__parent")
			end
			return n
		end
		return nil
	end

	-- A value as short text: like printing it, but an array shows its first few items, and
	-- what's deep inside shows as `…`, so a huge value never takes long.
	local SHOWN_ITEMS = 10
	local preview
	local function preview_items(x, meta, depth: number): string
		local floats = meta.of == "float"
		local parts = {}
		local total = V.size(x)
		local count = 0
		if x.vs == nil then
			for i = 1, math.min(#x, SHOWN_ITEMS) do
				parts[i] = preview(x[i], floats, depth + 1)
			end
			count = #parts
		else
			for _, k in x.ks do
				if k ~= HOLE then
					count += 1
					if count > SHOWN_ITEMS then
						break
					end
					parts[#parts + 1] = preview(k, false, depth + 1) .. ": " .. preview(x.vs[k], floats, depth + 1)
				end
			end
		end
		if total > SHOWN_ITEMS then
			parts[#parts + 1] = "…"
		end
		return "[" .. table.concat(parts, ", ") .. "]"
	end

	function preview(x, float: boolean?, depth: number?): string
		depth = depth or 0
		x = plain(x)
		if type(x) == "string" then
			return "\"" .. x .. "\""
		end
		if type(x) ~= "table" or V.gone(x) then
			return show(x, float, true)
		end
		local meta = getmetatable(x)
		local cas = meta and rawget(meta, "__cas")
		if cas == "Array" then
			if depth >= 2 then
				return "[…]"
			end
			return preview_items(x, meta, depth)
		elseif cas == "Grid" then
			if x.w * x.h <= SHOWN_ITEMS then
				return show(x)
			end
			return "Grid " .. x.w .. " by " .. x.h
		elseif cas == "Data" or (meta and rawget(meta, "__module")) then
			local name = if cas == "Data"
				then (meta.shown or meta.word)
				else (rawget(meta, "__shown") or meta.__name)
			if depth >= 2 then
				return name .. " { … }"
			end
			local parts = {}
			for _, entry in V.debug_inside(x, 0, 1000) do
				if entry[1] ~= "stateTime" and entry[1] ~= "stateOrigin" then
					parts[#parts + 1] = entry[1] .. ": " .. preview(entry[2], entry[3], depth + 1)
				end
			end
			if #parts == 0 then
				return name
			end
			return name .. " { " .. table.concat(parts, ", ") .. " }"
		end
		return show(x, float, true)
	end

	-- What's inside a value, from item `from` (counted from 0), at most `count`: a list of
	-- { name, value, float }, and how many there are in all.
	function V.debug_inside(x, from: number, count: number)
		local out = {}
		local meta = getmetatable(x)
		local cas = meta and rawget(meta, "__cas")
		local last = from + count
		if cas == "Array" then
			local floats = meta.of == "float"
			if x.vs == nil then
				for i = from + 1, math.min(#x, last) do
					out[#out + 1] = { tostring(i - 1), plain(x[i]), floats }
				end
				return out, #x
			end
			local at = 0
			for _, k in x.ks do
				if k ~= HOLE then
					if at >= last then
						break
					end
					if at >= from then
						out[#out + 1] = { preview(k), plain(x.vs[k]), floats }
					end
					at += 1
				end
			end
			return out, V.size(x)
		elseif cas == "Grid" then
			local floats = meta.of == "float"
			local total = x.w * x.h
			for i = from + 1, math.min(total, last) do
				local gx, gy = (i - 1) % x.w, (i - 1) // x.w
				out[#out + 1] = { "[" .. gx .. ", " .. gy .. "]", plain(x.cells[i]), floats }
			end
			return out, total
		elseif cas == "Data" then
			for i, k in meta.keys do
				if i > from and i <= last then
					out[#out + 1] = { meta.names[i], x[k], meta.floats[k] == true }
				end
			end
			return out, #meta.keys
		end
		-- A module: its state first, then its fields, those it gets with `like` first.
		local all = {}
		if rawget(x, "v_state") ~= nil then
			all[1] = { "state", rawget(x, "v_state"), false }
			all[2] = { "stateTime", V.state_time(x), true }
			all[3] = { "stateOrigin", rawget(x, "v_stateOrigin"), false }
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
		local done = {}
		for _, own in fields do
			for _, f in own do
				if not done[f[1]] then
					done[f[1]] = true
					all[#all + 1] = { f[2], rawget(x, f[1]), f[3] == true }
				end
			end
		end
		for i = from + 1, math.min(#all, last) do
			out[#out + 1] = all[i]
		end
		return out, #all
	end

	-- A value for the editor: its text, its type, its number (0 when nothing's inside it to
	-- look at) and how many things are inside it.
	function V.debug_describe(x, float: boolean?, ty: string?)
		x = plain(x)
		local text = preview(x, float)
		local word = ty
		if word == nil or word == "value" then
			word = if x == nil then "nothing" else V.kind(x)
		end
		if float and word == "int" then
			word = "float"
		end
		local count = inside_count(x)
		local ref = 0
		if count ~= nil and count > 0 then
			refs[#refs + 1] = x
			ref = #refs
		end
		return text, word, ref, count
	end

	-- What's inside the value numbered `ref`, each described, and how many there are in all.
	function V.debug_expand(ref: number, from: number, count: number)
		local x = refs[ref]
		if x == nil then
			return nil, 0
		end
		local entries, total = V.debug_inside(x, from, count)
		local out = {}
		for i, entry in entries do
			local text, word, r, n = V.debug_describe(entry[2], entry[3], nil)
			out[i] = { entry[1], text, word, r, n }
		end
		return out, total
	end

	-- Turns the debugger on: `h` is told of lines, `p` of problems, before they're reported.
	-- Gives back what the debugger uses to steer.
	function V.debugger(h, p)
		hit = h
		V.on_problem = function(message: string)
			if not V.is_trying() and p(message) then
				V.quit()
			end
		end
		return {
			on = function(yes: boolean)
				on = yes
			end,
			breaks = function(file: number, lines)
				local set = breaks[file]
				if set == nil then
					set = {}
					breaks[file] = set
				end
				table.clear(set)
				for _, line in lines do
					set[line] = true
				end
			end,
			top = function()
				return top
			end,
			-- A static field's value: `key` in the module's own table of them.
			static = function(module: string, key: string)
				local m = V.modules and V.modules[module]
				return if m then rawget(rawget(m, "__static"), key) else nil
			end,
			forget = function()
				table.clear(refs)
			end,
			describe = V.debug_describe,
			expand = V.debug_expand,
		}
	end
end
