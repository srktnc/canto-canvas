#pragma once
#include "canto.h"
#include <memory>
#include <string>
#include <stdexcept>
namespace canto {
inline std::string request(const std::string& json) {
    if (json.find('\0') != std::string::npos) throw std::invalid_argument("embedded NUL");
    std::unique_ptr<char, decltype(&canto_free_v1)> out(canto_request_v1(json.c_str()), canto_free_v1);
    if (!out) throw std::invalid_argument("invalid Canto input");
    return std::string(out.get());
}

class Session final {
    uint64_t handle = canto_open_v2();
public:
    Session() { if (!handle) throw std::runtime_error("cannot create Canto session"); }
    Session(const Session&) = delete;
    Session& operator=(const Session&) = delete;
    ~Session() { canto_close_v2(handle); }
    std::string send(const std::string& json) {
        auto* result = canto_send_v2(handle, reinterpret_cast<const uint8_t*>(json.data()), json.size());
        std::unique_ptr<char, decltype(&canto_free_v1)> out(result, canto_free_v1);
        if (!out) throw std::invalid_argument("invalid session or input");
        return std::string(out.get());
    }
};
}
