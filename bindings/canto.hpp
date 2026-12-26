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
}
