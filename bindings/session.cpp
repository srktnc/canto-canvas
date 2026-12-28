#include "canto.hpp"
#include <iostream>
int main() {
    canto::Session view;
    for (std::string line; std::getline(std::cin, line);)
        std::cout << view.send(line) << '\n';
}
