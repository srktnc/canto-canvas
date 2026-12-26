#include "canto.hpp"
#include <iostream>
#include <iterator>
int main() {
    std::string input((std::istreambuf_iterator<char>(std::cin)), {});
    std::cout << canto::request(input);
}
