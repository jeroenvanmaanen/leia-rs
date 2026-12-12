#!/usr/bin/env python3

import math

print('Compute rounding errors')

def log2(x):
    return math.log(x)/math.log(2)

def error(n,d,m):
    t1 = n * log2(n / (n + d))
    t2 = (d + m) * log2((d + m) / m)
    return t1 + t2

def show_error(n, d, m):
    e1 = error(n,d,m)
    e2 = error(m,d,n)
    print(f'{n:.6f}..{d:.6f}..{m:.6f} -> {e1:.8f} :: {e2:.8f}')

show_error(1, 1, 2)

print()

# Project a quarter circle onto the interval [1/2, 1] (equally-spaced angles are i/w, where 0/w corresponds to 1/2 and w/w corresponds to 1)
def p(i, w):
    return (1 + math.cos((math.pi*w - math.pi*i)/(2*w))) / 2

def show_p_error(i, w):
    p1 = p(i, w)
    p2 = p(i + 1, w);
    n = p1
    d = p2 - p1
    m = 1 - p2
    show_error(n * w, d * w, m * w)

for w in range(1, 100, 10):
    print()
    print(f'Width: w={w}')
    for i in range(w - 1):
        show_p_error(i, w)

print()
print('Width: w=1000')
for i in range(1, 999, 100):
    show_p_error(i, 1000)

print()
def data_given_model(n, m):
    w = n + m
    p = n / w
    lp = -log2(p)
    lc = -log2(1 - p)
    print(f'{n}*{lp:.6f} + {m}*{lc:.6f}')
    return -(n * log2(p) + m * log2(1 - p))

v1 = ([55, 55], [53, 53,   51, 51])
v2 = ([55, 55,   53, 53], [51, 51])

def summed_data_given_model(va, vb):
    la = len(va)
    lb = len(vb)
    sa = sum(va)
    sb = sum(vb)
    w = sa + sb
    p = sa / (w * la)
    lp = -log2(p)
    q = sb / (w * lb)
    lq = -log2(q)
    return sa*lp + sb*lq

dl1 = summed_data_given_model(v1[0], v1[1])
dl2 = summed_data_given_model(v2[0], v2[1])

print(f'Summed data given model: {v1} -> {dl1:.6f}')
print(f'Summed data given model: {v2} -> {dl2:.6f}')

def partition(vx):
    print()
    for i in range(1, len(vx)):
        va = vx[:i]
        vb = vx[i:]
        dl_x = summed_data_given_model(va, vb)
        print(f'Summed data given model: {va} :: {vb}  -> {dl_x:.6f}')
partition([5, 5, 3, 3, 1, 1])
partition([55, 55, 53, 53, 51, 51])

print()
def num_description_length(i):
    result = 0.0
    star = 0
    while i > 1:
        i = log2(i)
        result += i + 1
        star += 1
    return (star, result)

for i in range(1, 40):
    (star, dl) = num_description_length(i)
    print(f'Description length of {i} is approximately {dl:.6f} (*={star})')


for i in range(65530, 65540):
    (star, dl) = num_description_length(i)
    print(f'Description length of {i} is approximately {dl:.6f} (*={star})')
