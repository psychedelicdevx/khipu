local all, at = {}, 0

function init(args)
    for line in io.lines(args[1]) do
        local method, path, body = line:match("^(%S+) (%S+) ?(.*)$")
        all[#all + 1] = wrk.format(method, path, nil, body ~= "" and body or nil)
    end
end

function request()
    at = at % #all + 1
    return all[at]
end
