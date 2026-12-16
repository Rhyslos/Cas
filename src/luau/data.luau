---------------------------------------------------------------------------------------------
-- Data blocks
--
-- A data block's values are a table whose metatable is its shape (made by V.shape). A data
-- block is never changed once made: changing one of its values makes a new one (V.dwith), so
-- handing one over is a copy without copying anything, and a copy never changes the original.

-- A data block's shape: its name, its values' names in the order written, and which of them
-- are floats (so they show with their point).
-- `kinds`, given when the program saves, gives what each value is, for Save (saves.luau).
function V.shape(name: string, names: { string }, floats: { string }, kinds: (() -> { any })?)
	local keys = table.create(#names)
	for i, n in names do
		keys[i] = "v_" .. n
	end
	local is_float = {}
	for _, n in floats do
		is_float["v_" .. n] = true
	end
	return { __cas = "Data", word = name, names = names, keys = keys, floats = is_float, kinds = kinds }
end

-- sprint.speed: 3; gives a new data block with one value changed. The writer has made sure
-- `d` isn't nothing.
function V.dwith(d, key: string, value)
	local copy = table.clone(d)
	copy[key] = value
	return copy
end
