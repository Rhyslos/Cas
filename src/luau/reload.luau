---------------------------------------------------------------------------------------------
-- Reloading: new code put into a program while it runs (`cas run --reload`, and `--debug`).
--
-- Only an editor's session loads this: it's a chunk of its own, run after the runtime, given
-- its helpers and the inside table the runtime gives back with them. A plain run never loads
-- it. A program written for an editor's session keeps the top of the file's names in one table
-- (`V.top_table()`), which new code shares, so variables keep their values.
--
-- A reload happens between two frames, never inside one:
--
-- 1. `V.reload_prepare(plan)`: Cas (in Rust) has compared the old program with the new one,
--    and says what's new, what's gone and what changed type.
-- 2. The new code is loaded. Its modules, states and data blocks' shapes are made again, but
--    each in the same table as before (`V.module`, `V.state` and `V.shape` below), so every
--    module already made uses its module's new methods and blocks straight away. Of the top of
--    the file, only the variables the plan names (`V.fresh`, new ones and those whose type
--    changed) get their starting values; nothing else there runs again.
-- 3. `V.reload_migrate()`, which the new code calls once its definitions are made, before any
--    new variable's starting value: modules taken out are destroyed; each module made so far
--    gets its new fields' starting values and loses fields taken out; options taken out of a
--    state, and methods at the top of the file kept as values, are swapped for the new ones in
--    every value the program holds; each module's state is brought in line with its options
--    (`exit` and `enter` run as for any change); modules that now have an `update` join the
--    frame loop; and links written in a module that changed are made again.
-- 4. `V.reload_finish()` gives back what happened, counted, for the editor.
--
-- Code already under way (a task waiting, a timer's block, a tween) goes on with the code it
-- started with until it finishes, but anything it calls is found anew, so it calls new code.

local V, I = ...
local W, NONE = I.W, I.NONE
local move, has_updates, wide = I.move, I.has_updates, I.wide

do
	-- Every module made, with the order it was made in, so a reload can bring each up to
	-- date. Weak, so a module nothing else holds is let go.
	local live = setmetatable({}, { __mode = "k" })
	local count = 0
	local made = V.made
	function V.made(m, quiet)
		count += 1
		live[m] = count
		return made(m, quiet)
	end

	-- The table holding the top of the file's names, kept from one load of the code to the
	-- next.
	local top = nil
	function V.top_table()
		if top == nil then
			top = {}
		end
		return top
	end

	-- What the reload under way is working with: the plan, the modules, states and shapes made
	-- before it, and what it has found.
	local reusing = nil

	-- Every data block's shape, by its name.
	local shapes = {}
	local shape = V.shape
	function V.shape(name: string, names, floats, kinds)
		local made_now = shape(name, names, floats, kinds)
		local old = reusing and shapes[name]
		if old then
			-- The same table, changed in place: data blocks made before use it as theirs.
			table.clear(old)
			for k, v in made_now do
				old[k] = v
			end
			made_now = old
		end
		shapes[name] = made_now
		return made_now
	end

	-- A module made again keeps its table, emptied and filled with the new code, so every
	-- module made from it uses its new methods and blocks.
	local module = V.module
	function V.module(name: string, parent: string?, shown: string?)
		local made_now = module(name, parent, shown)
		local old = reusing and reusing.modules[name]
		if old == nil or rawget(old, "__module") ~= true then
			return made_now
		end
		-- Its static fields keep their values, as variables at the top of the file do.
		local statics = rawget(old, "__static")
		setmetatable(old, nil)
		table.clear(old)
		for k, v in made_now do
			old[k] = v
		end
		old.__index = old
		if statics then
			old.__static = setmetatable(statics, old)
		end
		return old
	end

	-- A state made again keeps each option that's still the same (the same path, inside the
	-- same option, and still a group or not), so values holding it hold the new state's.
	local state = V.state
	function V.state(name: string, paths: { string })
		local old = reusing and reusing.states[name]
		if old == nil then
			local made_now = state(name, paths)
			if reusing then
				reusing.defined[name] = made_now
			end
			return made_now
		end
		local made_now = {}
		local groups = {}
		for _, path in paths do
			local dot = string.find(path, "%.[^%.]*$")
			if dot then
				groups[string.sub(path, 1, dot - 1)] = true
			end
		end
		for _, path in paths do
			local dot = string.find(path, "%.[^%.]*$")
			local outer = if dot then made_now[string.sub(path, 1, dot - 1)] else nil
			local group = groups[path] == true
			local was = old[path]
			local option
			if was ~= nil and was.group == group and was.outer == outer then
				option = was
			else
				option = table.freeze({ state = name, path = path, outer = outer, group = group })
			end
			made_now[path] = option
			if not group then
				table.insert(made_now, option)
			end
		end
		made_now = table.freeze(made_now)
		V.states[name] = made_now
		reusing.defined[name] = made_now
		return made_now
	end

	-- Before the new code is loaded. `plan` says (as Luau keys, `v_hp`):
	--   fresh             top names to give their starting values (a set)
	--   dropped           top names taken out
	--   methods           methods at the top of the file in both, to swap where kept as values
	--   fields            by module: `start` (a set) and `drop` (a list) of fields
	--   statics           by module: the same, for its static fields
	--   states            by module: true when it starts again in its starting option (its
	--                     state's type changed, or it has a state now), false when it has none
	--   rebuilt           modules built on another module now: fields they lack are given
	--   relink            modules whose links changed
	--   dropped_modules   modules taken out
	--   data              by data block: values to clear in those made before
	--   dropped_states    states taken out
	function V.reload_prepare(plan)
		local old_methods = {}
		for _, key in plan.methods do
			old_methods[key] = V.top_table()[key]
		end
		reusing = {
			plan = plan,
			modules = V.modules or {},
			states = table.clone(V.states),
			defined = {},
			old_methods = old_methods,
			report = nil,
		}
		V.fresh = plan.fresh
	end

	-- A list of the modules made so far and not destroyed, in the order they were made.
	local function living()
		local all = {}
		for m in live do
			if V.gone(m) then
				live[m] = nil
			else
				table.insert(all, m)
			end
		end
		table.sort(all, function(a, b)
			return live[a] < live[b]
		end)
		return all
	end

	-- A module's chain: the modules it's built on, the outermost first, ending with its own.
	local function chain_of(m)
		local chain = {}
		local at = getmetatable(m)
		while at ~= nil do
			table.insert(chain, 1, at)
			at = rawget(at, "__parent")
		end
		return chain
	end

	local function quietly(f, ...)
		local ok, err = pcall(f, ...)
		if not ok and err ~= W.STOPPED and err ~= W.ENDED then
			if W.passes(err) then
				error(err, 0)
			end
			V.report(err)
		end
	end

	-- Swaps what was taken out (options of states, methods at the top of the file) for what
	-- takes its place, in a value and everything inside it, counting what's swapped.
	local NOTHING = {}
	local function swapper(swap, counted)
		local seen = {}
		local fix
		local function one(x, own)
			if type(x) == "table" then
				local to = swap[x]
				if to ~= nil then
					counted(x, to, own)
					if to == NOTHING then
						return nil
					end
					return to
				end
				fix(x)
			elseif type(x) == "function" then
				local to = swap[x]
				if to ~= nil then
					return to
				end
			end
			return x
		end
		-- An item of an array or grid: nothing is kept there as NONE.
		local function item(v)
			local to = one(v)
			if to == nil then
				return NONE
			end
			return to
		end
		function fix(x)
			if seen[x] then
				return
			end
			seen[x] = true
			local meta = getmetatable(x)
			local cas = meta and rawget(meta, "__cas")
			if cas == "Array" or cas == "Grid" then
				-- A loop going through it goes on through it as it was.
				V.changing(x)
			end
			if cas == "Array" then
				if x.vs == nil then
					for i = 1, #x do
						x[i] = item(x[i])
					end
				else
					for k, v in x.vs do
						x.vs[k] = item(v)
					end
				end
			elseif cas == "Grid" then
				for i, v in x.cells do
					x.cells[i] = item(v)
				end
			elseif cas == "Data" then
				for _, k in meta.keys do
					rawset(x, k, one(rawget(x, k)))
				end
			end
		end
		return one
	end

	function V.reload_migrate()
		local plan = reusing.plan
		local report = { live = {}, destroyed = {}, moved = {} }
		reusing.report = report
		local top = V.top_table()

		-- Top-level names taken out.
		for _, key in plan.dropped do
			top[key] = nil
		end
		for _, name in plan.dropped_states do
			V.states[name] = nil
		end

		-- Static fields: those taken out go, and new ones (and those whose type changed) get
		-- their starting values, once every module's new code is in.
		for name, f in plan.statics do
			local module = V.modules and V.modules[name]
			if module then
				local statics = rawget(module, "__static")
				for _, key in f.drop do
					rawset(statics, key, nil)
				end
				local start = rawget(module, "__start_static")
				if start and next(f.start) ~= nil then
					quietly(start, f.start)
				end
			end
		end

		-- Modules taken out: those made from them are destroyed.
		local all = living()
		for _, m in all do
			local name = rawget(getmetatable(m), "__name")
			if plan.dropped_modules[name] then
				report.destroyed[name] = (report.destroyed[name] or 0) + 1
				quietly(V.destroy, m)
			end
		end
		all = living()

		-- Each module's fields: new ones and those whose type changed get their starting
		-- values, and those taken out go.
		for _, m in all do
			local chain = chain_of(m)
			local name = rawget(chain[#chain], "__name")
			local states = plan.states[name]
			for _, c in chain do
				local cname = rawget(c, "__name")
				report.live[cname] = (report.live[cname] or 0) + 1
				local f = plan.fields[cname]
				local start = f and f.start or {}
				if plan.rebuilt[name] then
					-- Built on another module now: every field it lacks.
					start = table.clone(start)
					for _, field in rawget(c, "__fields") or {} do
						if rawget(m, field[1]) == nil then
							start[field[1]] = true
						end
					end
				end
				if f then
					for _, key in f.drop do
						rawset(m, key, nil)
					end
				end
				if states == false and c == chain[#chain] then
					rawset(m, "v_state", nil)
				end
				if next(start) ~= nil or (states == true and c == chain[#chain]) then
					local own = rawget(c, "__own")
					if own then
						if states == true and c == chain[#chain] then
							start = table.clone(start)
							start.v_state = true
						end
						quietly(own, m, nil, start)
					end
				end
			end
			if states ~= nil then
				rawset(m, "v_stateOrigin", nil)
			end
		end

		-- Options taken out of states, and methods at the top of the file made again, are
		-- swapped in every value the program holds.
		local swap = {}
		local any = false
		for name, old in reusing.states do
			local new = reusing.defined[name]
			for path, option in old do
				if type(path) == "string" and not option.group then
					if new == nil then
						if plan.dropped_states_set[name] then
							swap[option] = NOTHING
							any = true
						end
					elseif new[path] ~= option then
						local to = new[path]
						if to == nil or to.group then
							to = new[1] or NOTHING
						end
						swap[option] = to
						any = true
					end
				end
			end
		end
		for key, f in reusing.old_methods do
			local now = top[key]
			if f ~= nil and now ~= nil and now ~= f then
				swap[f] = now
				any = true
			end
		end
		if any then
			local moved = {}
			local function counted(from, to, own)
				local key = from.state .. "\0" .. from.path .. "\0" .. (if own then "1" else "0")
				local entry = moved[key]
				if entry == nil then
					entry = {
						state = from.state,
						from = from.path,
						to = if to == NOTHING then nil else to.path,
						own = own == true,
						count = 0,
					}
					moved[key] = entry
					table.insert(report.moved, entry)
				end
				entry.count += 1
			end
			local one = swapper(swap, counted)
			for key, value in top do
				if type(key) == "string" then
					top[key] = one(value)
				end
			end
			for _, m in all do
				for key, value in m do
					if type(key) == "string" and string.sub(key, 1, 2) == "v_" then
						if key == "v_state" then
							rawset(m, key, one(value, true))
						elseif key == "v_stateOrigin" then
							rawset(m, key, swap[value] == nil and value or nil)
						else
							rawset(m, key, one(value))
						end
					end
				end
			end
			-- Links to methods at the top of the file.
			local function relinked(by)
				for _, list in by do
					for _, link in list do
						if type(link) == "table" and type(link.method) == "function" then
							link.method = swap[link.method] or link.method
						end
					end
				end
			end
			relinked(wide)
			for _, m in all do
				local by = rawget(m, "__events")
				if by then
					relinked(by)
				end
			end
		end

		-- Values of data blocks whose values were taken out or changed type, held anywhere.
		if next(plan.data) ~= nil then
			local seen = {}
			local function clear(x)
				if type(x) ~= "table" or seen[x] then
					return
				end
				seen[x] = true
				local meta = getmetatable(x)
				local cas = meta and rawget(meta, "__cas")
				if cas == "Array" then
					for _, v in (if x.vs == nil then x else x.vs) do
						clear(v)
					end
				elseif cas == "Grid" then
					for _, v in x.cells do
						clear(v)
					end
				elseif cas == "Data" then
					local keys = plan.data[meta.word]
					if keys then
						for _, key in keys do
							rawset(x, key, nil)
						end
					end
					for _, k in meta.keys do
						clear(rawget(x, k))
					end
				end
			end
			for _, value in top do
				clear(value)
			end
			for _, m in all do
				for key, value in m do
					if type(key) == "string" and string.sub(key, 1, 2) == "v_" then
						clear(value)
					end
				end
			end
		end

		-- Each module's state brought in line: `exit` for options it has left, and `enter`
		-- for those it has come into, as for any change of state. Then `update` and links.
		local updating = {}
		for _, m in W.updaters do
			updating[m] = true
		end
		for _, m in all do
			if not V.gone(m) then
				local entered = rawget(m, "__path") or {}
				if entered[#entered] ~= rawget(m, "v_state") then
					rawset(m, "__since", W.now)
					quietly(move, m)
				end
			end
			if not V.gone(m) then
				local chain = chain_of(m)
				if not updating[m] and has_updates(chain[#chain]) then
					updating[m] = true
					table.insert(W.updaters, m)
				end
				for _, c in chain do
					local linking = rawget(c, "__linking")
					if linking and plan.relink[rawget(c, "__name")] then
						quietly(linking, m)
					end
				end
			end
		end
	end

	-- Once the new code is in: what happened, for the editor, and the reload is over.
	function V.reload_finish()
		local report = reusing and reusing.report
		reusing = nil
		V.fresh = nil
		return report
	end
end
