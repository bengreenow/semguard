#include <cstdlib>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

void bad_new_delete_mismatch() {
    int *arr = new int[10];
    free(arr);
    int *raw = (int *)malloc(sizeof(int));
    delete raw;
}

void good_new_delete_array() {
    int *arr = new int[10];
    delete[] arr;
}

std::size_t bad_use_after_move(std::string s) {
    std::string moved = std::move(s);
    return s.size() + moved.size();
}

std::size_t good_move_reassign(std::string s) {
    std::string moved = std::move(s);
    s = "fresh";
    return s.size() + moved.size();
}

class BadDtor {
public:
    ~BadDtor() {
        throw std::runtime_error("boom");
    }
};

class BaseMissingVirtualDtor {
public:
    virtual void run() {}
    ~BaseMissingVirtualDtor() {}
};

class BaseGoodVirtualDtor {
public:
    virtual void run() {}
    virtual ~BaseGoodVirtualDtor() {}
};

void bad_catch_by_value() {
    try {
        throw std::runtime_error("oops");
    } catch (std::runtime_error e) {
        (void)e;
    }
}

void good_catch_by_ref() {
    try {
        throw std::runtime_error("oops");
    } catch (const std::runtime_error &e) {
        (void)e;
    }
}

std::shared_ptr<int> bad_shared_ptr() {
    return std::shared_ptr<int>(new int(42));
}

std::shared_ptr<int> good_shared_ptr() {
    return std::make_shared<int>(42);
}

void bad_endl_loop(int n) {
    for (int i = 0; i < n; i++) {
        std::cerr << i << std::endl;
    }
}
