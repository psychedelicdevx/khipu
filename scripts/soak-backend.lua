local token = os.getenv("TOKEN") or ""
local paths = { "/health", "/me", "/api/notes", "/" }
local turn = 0

request = function()
    turn = turn + 1
    return wrk.format("GET", paths[turn % #paths + 1], { authorization = "Bearer " .. token })
end
